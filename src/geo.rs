use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LatLon {
    pub lat: f64,
    pub lon: f64,
}

impl LatLon {
    pub fn new(lat: f64, lon: f64) -> Self {
        Self { lat, lon }
    }

    pub fn tile_coord(self) -> TileCoord {
        TileCoord {
            lat: self.lat.floor() as i16,
            lon: self.lon.floor() as i16,
        }
    }

    pub fn grid_index(self, size: GridSize) -> GridIndex {
        let n = size.side() as f64;
        let frac_lat = self.lat - self.lat.floor();
        let frac_lon = self.lon - self.lon.floor();
        GridIndex {
            row: ((1.0 - frac_lat) * (n - 1.0)).round() as u16,
            col: (frac_lon * (n - 1.0)).round() as u16,
        }
    }

    pub fn haversine(self, other: LatLon) -> f64 {
        const R: f64 = 6371.0;
        let dlat = (other.lat - self.lat).to_radians();
        let dlon = (other.lon - self.lon).to_radians();
        let lat1 = self.lat.to_radians();
        let lat2 = other.lat.to_radians();
        let a = (dlat / 2.0).sin().powi(2) + lat1.cos() * lat2.cos() * (dlon / 2.0).sin().powi(2);
        R * 2.0 * a.sqrt().asin()
    }
}

impl fmt::Display for LatLon {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.6}, {:.6}", self.lat, self.lon)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TileCoord {
    pub lat: i16,
    pub lon: i16,
}

impl TileCoord {
    pub fn filename(self) -> String {
        format!("{self}.hgt")
    }

    pub fn max_filename(self) -> String {
        format!("{self}.max")
    }

    pub fn url(self) -> String {
        let ns = if self.lat >= 0 { 'N' } else { 'S' };
        let dir = format!("{}{:02}", ns, self.lat.abs());
        let file = self.filename();
        format!("https://elevation-tiles-prod.s3.amazonaws.com/skadi/{dir}/{file}.gz")
    }

    pub fn to_latlon(self, index: GridIndex, size: GridSize) -> LatLon {
        let n = size.side() as f64;
        let lat = self.lat as f64 + (1.0 - index.row as f64 / (n - 1.0));
        let lon = self.lon as f64 + index.col as f64 / (n - 1.0);
        LatLon::new(lat, lon)
    }
}

impl fmt::Display for TileCoord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ns = if self.lat >= 0 { 'N' } else { 'S' };
        let ew = if self.lon >= 0 { 'E' } else { 'W' };
        write!(f, "{}{:02}{}{:03}", ns, self.lat.abs(), ew, self.lon.abs())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridIndex {
    pub row: u16,
    pub col: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridSize {
    Srtm1,
    Srtm3,
}

impl GridSize {
    pub fn side(self) -> u16 {
        match self {
            GridSize::Srtm1 => 3601,
            GridSize::Srtm3 => 1201,
        }
    }

    pub fn stride(self) -> i32 {
        (self.side() - 1) as i32
    }

    pub fn from_byte_count(bytes: usize) -> Option<Self> {
        match bytes {
            25_934_402 => Some(GridSize::Srtm1),
            2_884_802 => Some(GridSize::Srtm3),
            _ => None,
        }
    }
}

#[inline]
pub fn resolve_global(
    center_tile: TileCoord,
    center_index: GridIndex,
    dr: i32,
    dc: i32,
    stride: i32,
) -> (TileCoord, GridIndex) {
    let global_row = center_index.row as i32 + dr;
    let global_col = center_index.col as i32 + dc;

    if (global_row as u32) < stride as u32 && (global_col as u32) < stride as u32 {
        return (
            center_tile,
            GridIndex {
                row: global_row as u16,
                col: global_col as u16,
            },
        );
    }

    let tile_dr = global_row.div_euclid(stride);
    let tile_dc = global_col.div_euclid(stride);
    let local_row = global_row.rem_euclid(stride) as u16;
    let local_col = global_col.rem_euclid(stride) as u16;

    let coord = TileCoord {
        lat: center_tile.lat - tile_dr as i16,
        lon: center_tile.lon + tile_dc as i16,
    };

    (
        coord,
        GridIndex {
            row: local_row,
            col: local_col,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_coord_from_latlon() {
        #[track_caller]
        fn case(lat: f64, lon: f64, expected_lat: i16, expected_lon: i16) {
            let ll = LatLon::new(lat, lon);
            let tc = ll.tile_coord();
            assert_eq!(
                tc,
                TileCoord {
                    lat: expected_lat,
                    lon: expected_lon
                }
            );
        }

        case(47.6, -122.3, 47, -123);
        case(0.5, 0.5, 0, 0);
        case(-33.8, 151.2, -34, 151);
    }

    #[test]
    fn grid_index_from_latlon() {
        let ll = LatLon::new(47.5, -122.5);
        let idx = ll.grid_index(GridSize::Srtm3);
        assert_eq!(idx.row, 600);
        assert_eq!(idx.col, 600);
    }

    #[test]
    fn haversine_distance() {
        let a = LatLon::new(47.6062, -122.3321);
        let b = LatLon::new(47.6062, -122.3321);
        assert!((a.haversine(b) - 0.0).abs() < 0.001);

        let c = LatLon::new(48.0, -122.0);
        let dist = a.haversine(c);
        assert!(dist > 40.0 && dist < 60.0);
    }

    #[test]
    fn tile_coord_filename() {
        #[track_caller]
        fn case(lat: i16, lon: i16, expected: &str) {
            assert_eq!(TileCoord { lat, lon }.filename(), expected);
        }

        case(47, -123, "N47W123.hgt");
        case(-34, 151, "S34E151.hgt");
        case(0, 0, "N00E000.hgt");
    }

    #[test]
    fn tile_coord_to_latlon() {
        let coord = TileCoord { lat: 47, lon: -123 };
        let idx = GridIndex { row: 0, col: 0 };
        let ll = coord.to_latlon(idx, GridSize::Srtm3);
        assert!((ll.lat - 48.0).abs() < 0.001);
        assert!((ll.lon - (-123.0)).abs() < 0.001);

        let idx2 = GridIndex {
            row: 1200,
            col: 1200,
        };
        let ll2 = coord.to_latlon(idx2, GridSize::Srtm3);
        assert!((ll2.lat - 47.0).abs() < 0.001);
        assert!((ll2.lon - (-122.0)).abs() < 0.001);
    }

    #[test]
    fn resolve_global_same_tile() {
        let center = TileCoord { lat: 47, lon: -123 };
        let idx = GridIndex { row: 600, col: 600 };
        let (tc, gi) = resolve_global(center, idx, 0, 0, 1200);
        assert_eq!(tc, center);
        assert_eq!(gi, idx);
    }

    #[test]
    fn resolve_global_crosses_tile() {
        let center = TileCoord { lat: 47, lon: -123 };
        let idx = GridIndex { row: 0, col: 0 };
        let (tc, gi) = resolve_global(center, idx, -1, -1, 1200);
        assert_eq!(tc, TileCoord { lat: 48, lon: -124 });
        assert_eq!(
            gi,
            GridIndex {
                row: 1199,
                col: 1199
            }
        );
    }

    #[test]
    fn grid_size_from_bytes() {
        assert_eq!(GridSize::from_byte_count(25_934_402), Some(GridSize::Srtm1));
        assert_eq!(GridSize::from_byte_count(2_884_802), Some(GridSize::Srtm3));
        assert_eq!(GridSize::from_byte_count(100), None);
    }
}
