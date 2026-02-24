use std::io::Read;
use std::path::PathBuf;

use flate2::read::GzDecoder;
use rustc_hash::FxHashMap;
use snafu::ResultExt;

use crate::error::*;
use crate::geo::{GridIndex, GridSize, LatLon, TileCoord};

pub struct Tile {
    pub size: GridSize,
    pub elevations: Vec<i16>,
    pub max_elevation: i16,
}

impl Tile {
    pub fn from_bytes(coord: TileCoord, bytes: &[u8]) -> Result<Self> {
        let size = GridSize::from_byte_count(bytes.len()).ok_or(Error::UnexpectedTileSize {
            size: bytes.len(),
            coord,
        })?;

        let n = size.side() as usize;
        let mut elevations = vec![0i16; n * n];

        // SAFETY: bytes.len() == n * n * 2, matching the layout of elevations
        unsafe {
            std::ptr::copy_nonoverlapping(
                bytes.as_ptr(),
                elevations.as_mut_ptr() as *mut u8,
                bytes.len(),
            );
        }

        for e in &mut elevations {
            *e = i16::from_be(*e);
        }

        let max_elevation = elevations.iter().copied().max().unwrap_or(i16::MIN);

        Ok(Self {
            size,
            elevations,
            max_elevation,
        })
    }

    pub fn get(&self, index: GridIndex) -> i16 {
        let n = self.size.side() as usize;
        self.elevations[index.row as usize * n + index.col as usize]
    }
}

pub struct TileCache {
    cache_dir: PathBuf,
    tiles: FxHashMap<TileCoord, Option<Tile>>,
}

impl TileCache {
    pub fn new() -> Result<Self> {
        let cache_dir = dirs();
        std::fs::create_dir_all(&cache_dir).context(CreateCacheDirSnafu { path: &cache_dir })?;
        Ok(Self {
            cache_dir,
            tiles: FxHashMap::default(),
        })
    }

    #[cfg(test)]
    pub fn with_tiles(tiles: FxHashMap<TileCoord, Option<Tile>>) -> Self {
        Self {
            cache_dir: PathBuf::from("/tmp/peak-bagger-test"),
            tiles,
        }
    }

    pub fn max_elevation(&mut self, coord: TileCoord) -> Result<Option<i16>> {
        if let Some(entry) = self.tiles.get(&coord) {
            return Ok(Some(entry.as_ref().map_or(i16::MIN, |t| t.max_elevation)));
        }
        let path = self.cache_dir.join(coord.max_filename());
        match std::fs::read(path) {
            Ok(bytes) if bytes.len() == 2 => Ok(Some(i16::from_be_bytes([bytes[0], bytes[1]]))),
            _ => Ok(None),
        }
    }

    pub fn get(&mut self, coord: TileCoord) -> Result<Option<&Tile>> {
        if !self.tiles.contains_key(&coord) {
            let tile = self.load(coord)?;
            self.tiles.insert(coord, tile);
        }
        Ok(self.tiles[&coord].as_ref())
    }

    pub fn elevation_at(&mut self, pos: LatLon) -> Result<Option<i16>> {
        let coord = pos.tile_coord();
        let tile = self.get(coord)?;
        let Some(tile) = tile else { return Ok(None) };
        let index = pos.grid_index(tile.size);
        Ok(Some(tile.get(index)))
    }

    fn write_max_elevation(&self, coord: TileCoord, max: i16) -> Result<()> {
        let path = self.cache_dir.join(coord.max_filename());
        std::fs::write(&path, max.to_be_bytes()).context(WriteTileCacheSnafu { path })?;
        Ok(())
    }

    fn load(&self, coord: TileCoord) -> Result<Option<Tile>> {
        let cached = self.cache_dir.join(coord.filename());
        if cached.exists() {
            let bytes = std::fs::read(&cached).context(ReadTileCacheSnafu { path: &cached })?;
            let tile = Tile::from_bytes(coord, &bytes)?;
            self.write_max_elevation(coord, tile.max_elevation)?;
            return Ok(Some(tile));
        }

        let url = coord.url();
        let response = reqwest::blocking::get(&url).context(DownloadTileSnafu { coord })?;

        if response.status() == reqwest::StatusCode::NOT_FOUND
            || response.status() == reqwest::StatusCode::FORBIDDEN
        {
            return Ok(None);
        }

        let compressed = response.bytes().context(ReadTileResponseSnafu { coord })?;

        let mut decoder = GzDecoder::new(&compressed[..]);
        let mut bytes = Vec::new();
        decoder
            .read_to_end(&mut bytes)
            .context(DecompressTileSnafu { coord })?;

        std::fs::write(&cached, &bytes).context(WriteTileCacheSnafu { path: &cached })?;

        let tile = Tile::from_bytes(coord, &bytes)?;
        self.write_max_elevation(coord, tile.max_elevation)?;
        Ok(Some(tile))
    }
}

fn dirs() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(home).join(".cache/peak-bagger")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_tile(side: u16, elevations: Vec<i16>) -> Tile {
        let size = if side == 3601 {
            GridSize::Srtm1
        } else {
            GridSize::Srtm3
        };
        let max_elevation = elevations.iter().copied().max().unwrap_or(i16::MIN);
        Tile {
            size,
            elevations,
            max_elevation,
        }
    }

    #[test]
    fn tile_from_bytes() {
        let side = 1201_usize;
        let total = side * side;
        let mut bytes = Vec::with_capacity(total * 2);
        for i in 0..total {
            let val = (i % 1000) as i16;
            bytes.extend_from_slice(&val.to_be_bytes());
        }
        let coord = TileCoord { lat: 47, lon: -123 };
        let tile = Tile::from_bytes(coord, &bytes).unwrap();
        assert_eq!(tile.size, GridSize::Srtm3);
        assert_eq!(tile.get(GridIndex { row: 0, col: 0 }), 0);
        assert_eq!(tile.get(GridIndex { row: 0, col: 1 }), 1);
    }

    #[test]
    fn tile_get() {
        let side = 1201_usize;
        let mut elevations = vec![0_i16; side * side];
        elevations[0] = 100;
        elevations[2 * side + 2] = 900;
        let tile = make_tile(1201, elevations);
        assert_eq!(tile.get(GridIndex { row: 0, col: 0 }), 100);
        assert_eq!(tile.get(GridIndex { row: 2, col: 2 }), 900);
    }

    #[test]
    fn cache_with_preloaded_tiles() {
        let coord = TileCoord { lat: 47, lon: -123 };
        let tile = make_tile(1201, vec![42; 1201 * 1201]);

        let mut tiles = FxHashMap::default();
        tiles.insert(coord, Some(tile));

        let mut cache = TileCache::with_tiles(tiles);
        let tile = cache.get(coord).unwrap().unwrap();
        assert_eq!(tile.get(GridIndex { row: 0, col: 0 }), 42);
    }

    #[test]
    fn cache_missing_tile() {
        let mut tiles = FxHashMap::default();
        tiles.insert(TileCoord { lat: 90, lon: 0 }, None);

        let mut cache = TileCache::with_tiles(tiles);
        let tile = cache.get(TileCoord { lat: 90, lon: 0 }).unwrap();
        assert!(tile.is_none());
    }
}
