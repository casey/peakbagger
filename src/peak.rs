use crate::error::*;
use crate::geo::{GridIndex, GridSize, LatLon, TileCoord, resolve_global};
use crate::tile::TileCache;

struct CachedTile {
    coord: TileCoord,
    elev_ptr: *const i16,
    side: usize,
    max_elevation: i16,
}

impl CachedTile {
    fn new(cache: &mut TileCache, coord: TileCoord, min_elevation: i16) -> Result<Self> {
        let mut ct = Self {
            coord,
            elev_ptr: std::ptr::null(),
            side: 0,
            max_elevation: i16::MIN,
        };
        ct.update(cache, coord, min_elevation)?;
        Ok(ct)
    }

    fn update(
        &mut self,
        cache: &mut TileCache,
        coord: TileCoord,
        min_elevation: i16,
    ) -> Result<()> {
        self.coord = coord;
        if let Some(max) = cache.max_elevation(coord)? {
            if max <= min_elevation {
                self.elev_ptr = std::ptr::null();
                self.side = 0;
                self.max_elevation = max;
                return Ok(());
            }
        }
        match cache.get(coord)? {
            Some(tile) => {
                self.elev_ptr = tile.elevations.as_ptr();
                self.side = tile.size.side() as usize;
                self.max_elevation = tile.max_elevation;
            }
            None => {
                self.elev_ptr = std::ptr::null();
                self.side = 0;
                self.max_elevation = i16::MIN;
            }
        }
        Ok(())
    }

    #[inline]
    fn elevation(
        &mut self,
        cache: &mut TileCache,
        coord: TileCoord,
        index: GridIndex,
    ) -> Result<Option<i16>> {
        if coord != self.coord {
            self.update(cache, coord, i16::MIN)?;
        }
        Ok(self.elevation_fast(index))
    }

    #[inline]
    fn elevation_fast(&self, index: GridIndex) -> Option<i16> {
        if self.elev_ptr.is_null() {
            return None;
        }
        let i = index.row as usize * self.side + index.col as usize;
        // SAFETY: The pointer is into a Vec<i16> owned by TileCache.
        // Vec heap data is stable across moves (HashMap resize), and
        // tiles are never removed from the cache.
        Some(unsafe { *self.elev_ptr.add(i) })
    }
}

pub struct PeakCandidate {
    pub pos: LatLon,
    pub elevation: i16,
    pub distance_km: f64,
}

pub fn find_next_peak(
    cache: &mut TileCache,
    origin: LatLon,
    min_elevation: i16,
) -> Result<PeakCandidate> {
    let tile_coord = origin.tile_coord();

    let tile = cache.get(tile_coord)?;
    let size = tile.map(|t| t.size).unwrap_or(GridSize::Srtm3);
    let stride = size.stride();

    let center = origin.grid_index(size);

    let mut best: Option<PeakCandidate> = None;

    let mut cached = CachedTile::new(cache, tile_coord, min_elevation)?;

    for ring in 0.. {
        let cells = ring_cells(ring);

        for (dr, dc) in cells {
            let (coord, idx) = resolve_global(tile_coord, center, dr, dc, stride);

            if coord != cached.coord {
                cached.update(cache, coord, min_elevation)?;
            }

            if cached.max_elevation <= min_elevation {
                continue;
            }

            let elev = match cached.elevation_fast(idx) {
                Some(e) => e,
                None => continue,
            };

            if elev <= min_elevation {
                continue;
            }

            if !is_local_max(cache, &mut cached, tile_coord, center, stride, dr, dc, elev)? {
                continue;
            }

            let pos = coord.to_latlon(idx, size);
            let distance_km = origin.haversine(pos);

            let dominated = best.as_ref().is_some_and(|b| distance_km >= b.distance_km);

            if !dominated {
                best = Some(PeakCandidate {
                    pos,
                    elevation: elev,
                    distance_km,
                });
            }
        }

        if let Some(ref candidate) = best {
            let min_next_ring_dist = min_distance_for_ring(ring + 1, tile_coord, center, size);
            if min_next_ring_dist > candidate.distance_km {
                return Ok(best.unwrap());
            }
        }

        if ring > 0 && ring % 500 == 0 {
            let km = min_distance_for_ring(ring, tile_coord, center, size);
            eprint!("\rsearching... radius ~{km:.1} km");
        }
    }

    Err(Error::NoPeakFound)
}

fn is_local_max(
    cache: &mut TileCache,
    cached: &mut CachedTile,
    tile_coord: TileCoord,
    center: GridIndex,
    stride: i32,
    dr: i32,
    dc: i32,
    elev: i16,
) -> Result<bool> {
    for ndr in [-1, 0, 1] {
        for ndc in [-1, 0, 1] {
            if ndr == 0 && ndc == 0 {
                continue;
            }
            let (ncoord, nidx) = resolve_global(tile_coord, center, dr + ndr, dc + ndc, stride);
            let neighbor_elev = match cached.elevation(cache, ncoord, nidx)? {
                Some(e) => e,
                None => return Ok(false),
            };
            if neighbor_elev >= elev {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

fn min_distance_for_ring(
    ring: i32,
    tile_coord: TileCoord,
    center: GridIndex,
    size: GridSize,
) -> f64 {
    let stride = size.stride();
    let origin_pos = tile_coord.to_latlon(center, size);

    let corners = [(ring, 0), (-ring, 0), (0, ring), (0, -ring)];

    corners
        .iter()
        .map(|&(dr, dc)| {
            let (coord, idx) = resolve_global(tile_coord, center, dr, dc, stride);
            let pos = coord.to_latlon(idx, size);
            origin_pos.haversine(pos)
        })
        .fold(f64::MAX, f64::min)
}

fn ring_cells(ring: i32) -> Vec<(i32, i32)> {
    if ring == 0 {
        return vec![(0, 0)];
    }

    let mut cells = Vec::with_capacity((8 * ring) as usize);

    for dc in -ring..=ring {
        cells.push((-ring, dc));
    }

    for dc in -ring..=ring {
        cells.push((ring, dc));
    }

    for dr in (-ring + 1)..ring {
        cells.push((dr, -ring));
    }

    for dr in (-ring + 1)..ring {
        cells.push((dr, ring));
    }

    cells
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tile::Tile;
    use rustc_hash::FxHashMap;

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
    fn ring_cells_zero() {
        let cells = ring_cells(0);
        assert_eq!(cells, vec![(0, 0)]);
    }

    #[test]
    fn ring_cells_one() {
        let cells = ring_cells(1);
        assert_eq!(cells.len(), 8);
        assert!(cells.contains(&(-1, -1)));
        assert!(cells.contains(&(-1, 0)));
        assert!(cells.contains(&(-1, 1)));
        assert!(cells.contains(&(1, -1)));
        assert!(cells.contains(&(1, 0)));
        assert!(cells.contains(&(1, 1)));
        assert!(cells.contains(&(0, -1)));
        assert!(cells.contains(&(0, 1)));
    }

    #[test]
    fn find_peak_in_synthetic_grid() {
        let side = 1201_usize;
        let mut elevations = vec![10_i16; side * side];

        elevations[100 * side + 100] = 500;

        let coord = TileCoord { lat: 47, lon: -123 };
        let tile = make_tile(1201, elevations);

        let mut tiles = FxHashMap::default();
        tiles.insert(coord, Some(tile));

        let pad_coords = [
            TileCoord { lat: 48, lon: -124 },
            TileCoord { lat: 48, lon: -123 },
            TileCoord { lat: 48, lon: -122 },
            TileCoord { lat: 47, lon: -124 },
            TileCoord { lat: 47, lon: -122 },
            TileCoord { lat: 46, lon: -124 },
            TileCoord { lat: 46, lon: -123 },
            TileCoord { lat: 46, lon: -122 },
        ];

        for c in pad_coords {
            tiles.insert(c, Some(make_tile(1201, vec![5; side * side])));
        }

        let mut cache = TileCache::with_tiles(tiles);

        let origin = coord.to_latlon(GridIndex { row: 99, col: 99 }, GridSize::Srtm3);
        let peak = find_next_peak(&mut cache, origin, 0).unwrap();
        assert_eq!(peak.elevation, 500);
        assert!(peak.distance_km < 1.0);
    }

    #[test]
    fn find_peak_respects_min_elevation() {
        let side = 1201_usize;
        let mut elevations = vec![10_i16; side * side];

        elevations[100 * side + 100] = 50;
        elevations[200 * side + 200] = 200;

        let coord = TileCoord { lat: 47, lon: -123 };
        let tile = make_tile(1201, elevations);

        let mut tiles = FxHashMap::default();
        tiles.insert(coord, Some(tile));

        let pad_coords = [
            TileCoord { lat: 48, lon: -124 },
            TileCoord { lat: 48, lon: -123 },
            TileCoord { lat: 48, lon: -122 },
            TileCoord { lat: 47, lon: -124 },
            TileCoord { lat: 47, lon: -122 },
            TileCoord { lat: 46, lon: -124 },
            TileCoord { lat: 46, lon: -123 },
            TileCoord { lat: 46, lon: -122 },
        ];

        for c in pad_coords {
            tiles.insert(c, Some(make_tile(1201, vec![5; side * side])));
        }

        let mut cache = TileCache::with_tiles(tiles);

        let origin = coord.to_latlon(GridIndex { row: 99, col: 99 }, GridSize::Srtm3);
        let peak = find_next_peak(&mut cache, origin, 100).unwrap();
        assert_eq!(peak.elevation, 200);
    }
}
