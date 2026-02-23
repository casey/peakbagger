use std::path::{Path, PathBuf};

use snafu::ResultExt;

use crate::error::*;
use crate::geo::LatLon;

#[derive(Debug)]
pub struct PeakRecord {
    pub number: u32,
    pub elevation: i16,
    pub distance_km: f64,
    pub pos: LatLon,
    pub location: String,
    pub bagged: bool,
}

#[derive(Debug)]
pub struct Journey {
    pub path: PathBuf,
    pub peaks: Vec<PeakRecord>,
}

impl Journey {
    pub fn create(path: &Path, elevation: i16, pos: LatLon, location: String) -> Result<Self> {
        if path.exists() {
            return Err(Error::PeaksFileExists {
                path: path.to_path_buf(),
            });
        }

        let peak = PeakRecord {
            number: 1,
            elevation,
            distance_km: 0.0,
            pos,
            location,
            bagged: false,
        };

        let journey = Self {
            path: path.to_path_buf(),
            peaks: vec![peak],
        };

        journey.write()?;
        Ok(journey)
    }

    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Err(Error::PeaksFileNotFound {
                path: path.to_path_buf(),
            });
        }

        let contents = std::fs::read_to_string(path).context(ReadPeaksFileSnafu { path })?;

        let mut peaks = Vec::new();

        for (i, line) in contents.lines().enumerate() {
            if i == 0 {
                continue;
            }

            let fields = line.split('\t').collect::<Vec<_>>();
            if fields.len() < 6 {
                return Err(Error::ParsePeaksFile { line: i + 1 });
            }

            let number = fields[0]
                .parse::<u32>()
                .map_err(|_| Error::ParsePeaksFile { line: i + 1 })?;
            let elevation = fields[1]
                .trim_end_matches('m')
                .parse::<f64>()
                .map_err(|_| Error::ParsePeaksFile { line: i + 1 })?
                as i16;
            let distance_km = fields[2]
                .trim_end_matches("km")
                .parse::<f64>()
                .map_err(|_| Error::ParsePeaksFile { line: i + 1 })?;
            let lat = fields[3]
                .parse::<f64>()
                .map_err(|_| Error::ParsePeaksFile { line: i + 1 })?;
            let lon = fields[4]
                .parse::<f64>()
                .map_err(|_| Error::ParsePeaksFile { line: i + 1 })?;
            let location = fields[5].to_string();
            let bagged = fields.get(6).is_some_and(|s| *s == "bagged");

            peaks.push(PeakRecord {
                number,
                elevation,
                distance_km,
                pos: LatLon::new(lat, lon),
                location,
                bagged,
            });
        }

        Ok(Self {
            path: path.to_path_buf(),
            peaks,
        })
    }

    pub fn write(&self) -> Result {
        let mut out =
            String::from("number\televation\tdistance\tlatitude\tlongitude\tlocation\tstatus\n");

        for peak in &self.peaks {
            let status = if peak.bagged { "bagged" } else { "" };
            out.push_str(&format!(
                "{}\t{:.1}m\t{:.1}km\t{:.6}\t{:.6}\t{}\t{}\n",
                peak.number,
                peak.elevation as f64,
                peak.distance_km,
                peak.pos.lat,
                peak.pos.lon,
                peak.location,
                status
            ));
        }

        std::fs::write(&self.path, out).context(WritePeaksFileSnafu { path: &self.path })
    }

    pub fn current_target(&self) -> Result<&PeakRecord> {
        self.peaks
            .iter()
            .find(|p| !p.bagged)
            .ok_or(Error::NoUnbaggedPeak)
    }

    pub fn bag(&mut self, number: u32) -> Result {
        let target = self.current_target()?;
        if target.number != number {
            return Err(Error::NotCurrentTarget { number });
        }

        let idx = self
            .peaks
            .iter()
            .position(|p| p.number == number)
            .ok_or(Error::NoPeaks)?;

        self.peaks[idx].bagged = true;
        Ok(())
    }

    pub fn add_peak(&mut self, elevation: i16, distance_km: f64, pos: LatLon, location: String) {
        let number = self.peaks.len() as u32 + 1;
        self.peaks.push(PeakRecord {
            number,
            elevation,
            distance_km,
            pos,
            location,
            bagged: false,
        });
    }

    pub fn last_bagged_elevation(&self) -> i16 {
        self.peaks
            .iter()
            .rev()
            .find(|p| p.bagged)
            .map(|p| p.elevation)
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_and_load_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("peaks.tsv");

        let pos = LatLon::new(47.6062, -122.3321);
        Journey::create(&path, 47, pos, "foo, bar".to_string()).unwrap();

        let journey = Journey::load(&path).unwrap();
        assert_eq!(journey.peaks.len(), 1);
        assert_eq!(journey.peaks[0].number, 1);
        assert_eq!(journey.peaks[0].elevation, 47);
        assert!(!journey.peaks[0].bagged);
    }

    #[test]
    fn create_fails_if_exists() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("peaks.tsv");

        let pos = LatLon::new(0.0, 0.0);
        Journey::create(&path, 0, pos, "foo".to_string()).unwrap();

        let err = Journey::create(&path, 0, pos, "foo".to_string()).unwrap_err();
        assert!(err.to_string().contains("already exists"));
    }

    #[test]
    fn bag_and_add() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("peaks.tsv");

        let pos = LatLon::new(47.0, -122.0);
        let mut journey = Journey::create(&path, 47, pos, "foo".to_string()).unwrap();

        journey.bag(1).unwrap();
        assert!(journey.peaks[0].bagged);

        journey.add_peak(128, 5.3, LatLon::new(47.1, -122.1), "bar".to_string());
        journey.write().unwrap();

        let reloaded = Journey::load(&path).unwrap();
        assert_eq!(reloaded.peaks.len(), 2);
        assert!(reloaded.peaks[0].bagged);
        assert!(!reloaded.peaks[1].bagged);
        assert_eq!(reloaded.peaks[1].elevation, 128);
    }

    #[test]
    fn bag_wrong_number() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("peaks.tsv");

        let pos = LatLon::new(47.0, -122.0);
        let mut journey = Journey::create(&path, 47, pos, "foo".to_string()).unwrap();

        let err = journey.bag(2).unwrap_err();
        assert!(err.to_string().contains("not the current target"));
    }

    #[test]
    fn current_target() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("peaks.tsv");

        let pos = LatLon::new(47.0, -122.0);
        let journey = Journey::create(&path, 47, pos, "foo".to_string()).unwrap();

        let target = journey.current_target().unwrap();
        assert_eq!(target.number, 1);
    }
}
