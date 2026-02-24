use snafu::Snafu;
use std::path::PathBuf;

use crate::geo::TileCoord;

pub type Result<T = (), E = Error> = std::result::Result<T, E>;

#[derive(Debug, Snafu)]
#[snafu(visibility(pub(crate)))]
pub enum Error {
    #[snafu(display("failed to create cache directory `{}`", path.display()))]
    CreateCacheDir {
        source: std::io::Error,
        path: PathBuf,
    },
    #[snafu(display("failed to download tile {coord}"))]
    DownloadTile {
        source: reqwest::Error,
        coord: TileCoord,
    },
    #[snafu(display("tile {coord} not found on server"))]
    TileNotFound { coord: TileCoord },
    #[snafu(display("failed to read tile response for {coord}"))]
    ReadTileResponse {
        source: reqwest::Error,
        coord: TileCoord,
    },
    #[snafu(display("failed to decompress tile {coord}"))]
    DecompressTile {
        source: std::io::Error,
        coord: TileCoord,
    },
    #[snafu(display("unexpected tile size {} for {coord}", size))]
    UnexpectedTileSize { size: usize, coord: TileCoord },
    #[snafu(display("failed to write tile cache `{}`", path.display()))]
    WriteTileCache {
        source: std::io::Error,
        path: PathBuf,
    },
    #[snafu(display("failed to read tile cache `{}`", path.display()))]
    ReadTileCache {
        source: std::io::Error,
        path: PathBuf,
    },
    #[snafu(display("failed to reverse geocode"))]
    ReverseGeocode { source: reqwest::Error },
    #[snafu(display("failed to parse geocode response"))]
    ParseGeocodeResponse { source: serde_json::Error },
    #[snafu(display("failed to read peaks file `{}`", path.display()))]
    ReadPeaksFile {
        source: std::io::Error,
        path: PathBuf,
    },
    #[snafu(display("failed to write peaks file `{}`", path.display()))]
    WritePeaksFile {
        source: std::io::Error,
        path: PathBuf,
    },
    #[snafu(display("failed to parse peaks file at line {line}"))]
    ParsePeaksFile { line: usize },
    #[snafu(display("peaks file already exists: `{}`", path.display()))]
    PeaksFileExists { path: PathBuf },
    #[snafu(display("peaks file not found: `{}`", path.display()))]
    PeaksFileNotFound { path: PathBuf },
    #[snafu(display("peak {number} is not the current target"))]
    NotCurrentTarget { number: u32 },
    #[snafu(display("no peaks in journey"))]
    NoPeaks,
    #[snafu(display("no unbagged peak"))]
    NoUnbaggedPeak,
    #[snafu(display("no peak found"))]
    NoPeakFound,
    #[snafu(display("HOME environment variable not set"))]
    HomeDirNotFound,
    #[snafu(display("failed to create config directory `{}`", path.display()))]
    CreateConfigDir {
        source: std::io::Error,
        path: PathBuf,
    },
}
