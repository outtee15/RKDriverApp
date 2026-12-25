use crate::wire::{REPORT_LEN, Report};
use anyhow::{Context, Result, bail};
use hidapi::{HidApi, HidDevice};

pub const USAGE_PAGE: u16 = 0xFFA0;
pub const USAGE: u16 = 1;

/// Moves raw reports. Abstracted so the protocol can be tested without a keyboard.
pub trait Transport: Send {
    fn write(&mut self, report: &Report) -> Result<()>;
    /// `Ok(None)` means nothing arrived within the timeout.
    fn read(&mut self, timeout_ms: i32) -> Result<Option<Report>>;
}

pub struct HidTransport(HidDevice);

impl Transport for HidTransport {
    fn write(&mut self, report: &Report) -> Result<()> {
        // Windows wants the (unused) report id in front.
        let mut buf = [0u8; REPORT_LEN + 1];
        buf[1..].copy_from_slice(report);
        self.0.write(&buf).context("writing to the keyboard")?;
        Ok(())
    }

    fn read(&mut self, timeout_ms: i32) -> Result<Option<Report>> {
        let mut buf = [0u8; REPORT_LEN];
        match self.0.read_timeout(&mut buf, timeout_ms).context("reading from the keyboard")? {
            0 => Ok(None),
            _ => Ok(Some(buf)),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub vid: u16,
    pub pid: u16,
    pub product: String,
    pub path: std::ffi::CString,
}

/// Lists connected keyboards that expose the configuration interface.
pub fn list(api: &mut HidApi) -> Result<Vec<Found>> {
    api.refresh_devices()?;
    Ok(api
        .device_list()
        .filter(|d| d.usage_page() == USAGE_PAGE && d.usage() == USAGE)
        .filter(|d| crate::models::by_id(d.vendor_id(), d.product_id()).is_some())
        .map(|d| Found {
            vid: d.vendor_id(),
            pid: d.product_id(),
            product: d.product_string().unwrap_or("").trim().to_string(),
            path: d.path().to_owned(),
        })
        .collect())
}

pub fn open(api: &HidApi, found: &Found) -> Result<HidTransport> {
    match api.open_path(&found.path) {
        Ok(d) => Ok(HidTransport(d)),
        Err(e) => bail!("could not open {}: {e}", found.product),
    }
}
