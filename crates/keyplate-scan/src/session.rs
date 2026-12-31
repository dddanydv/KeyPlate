use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScanSource {
    Platen,
    Adf,
    AdfDuplex,
}

impl ScanSource {
    pub fn as_wsd_str(self) -> &'static str {
        match self {
            Self::Platen => "Platen",
            Self::Adf => "ADF",
            Self::AdfDuplex => "ADFDuplex",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScanColorMode {
    Color,
    Grayscale,
    BlackAndWhite,
}

impl ScanColorMode {
    pub fn as_wsd_str(self) -> &'static str {
        match self {
            Self::Color => "RGB24",
            Self::Grayscale => "Grayscale8",
            Self::BlackAndWhite => "BlackAndWhite1",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScanFormat {
    Jpeg,
    PdfA,
    Tiff,
}

impl ScanFormat {
    pub fn as_wsd_str(self) -> &'static str {
        match self {
            Self::Jpeg => "jfif",
            Self::PdfA => "pdf-a",
            Self::Tiff => "tiff-single-uncompressed",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::PdfA => "pdf",
            Self::Tiff => "tif",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScanPaperSize {
    A4,
    A3,
    A5,
    Letter,
    Auto,
}

impl ScanPaperSize {
    /// Dimensioni in millesimi di pollice (unità standard WSD-Scan).
    pub fn dimensions_mils(self) -> Option<(u32, u32)> {
        match self {
            Self::A4 => Some((8268, 11693)),
            Self::A3 => Some((11693, 16535)),
            Self::A5 => Some((5827, 8268)),
            Self::Letter => Some((8500, 11000)),
            Self::Auto => None,
        }
    }

    /// Dimensioni in trecentesimi di pollice (1/300 in, unità standard eSCL / AirScan).
    pub fn dimensions_three_hundredths(self) -> Option<(u32, u32)> {
        let (w_mils, h_mils) = self.dimensions_mils()?;
        Some(((w_mils * 3 + 5) / 10, (h_mils * 3 + 5) / 10))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanRequest {
    pub source: ScanSource,
    pub dpi: u32,
    pub color: ScanColorMode,
    pub format: ScanFormat,
    pub paper: ScanPaperSize,
    #[serde(default)]
    pub brightness: i32,
    #[serde(default)]
    pub contrast: i32,
}

#[derive(Debug, Clone)]
pub struct ScannedPage {
    pub index: usize,
    pub extension: String,
    pub bytes: Vec<u8>,
}
