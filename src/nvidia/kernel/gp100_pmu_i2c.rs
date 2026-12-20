//! GP100 (Tesla P100) board power over the LS PMU I2C RPC path — preflight and explicit refusal.
//!
//! PR #2034's GP104 session (`gp104_pmu_i2c.rs`) cannot run on GP100: it boots a GP106 SEC2/ACR
//! from `gp104-runtime.fw` and a GP104 PMU loader; GP100 has no SEC2 and its PMU RTOS lives in
//! `gp100.fw` (`gp100_pmu.rs`). The P100 VBIOS parse and the I2C RPC client (core
//! `gp100_power_sensor::parse_layout_from_prom` and `pmu_i2c::p100_read_board_power`) are ready
//! and unit tested, but no GP100 runtime session is started here: a serving-safe GP100 PMU RTOS
//! mode, the firmware's I2C surface offset and the RTOS bootstrap of FECS/GPCCS must be
//! confirmed on the card first. `report_preflight` only reads the VBIOS PROM and logs the parsed
//! layout (or the refusal); `Session::start` always refuses without touching the GPU.

use core::ffi::c_void;
use nv_rs_core::gpu::gp100_power_sensor::{self, Layout};

unsafe extern "C" {
    fn nv_rs_pci_read32(pci: *mut c_void, offset: u64, value: *mut u32) -> i32;
    fn nv_rs_bringup_note(pci: *mut c_void, code: u32, value: u32);
    fn nv_rs_gp100_pmu_i2c_log(pci: *mut c_void, kind: u32, a: u32, b: u32, c: u32);
}

const NOTE_GP100_PMU_I2C: u32 = 0x5049_1001;
const NOTE_GP100_PMU_I2C_DETAIL: u32 = 0x5049_1002;

/// Same shape as `gp104_pmu_i2c::StartError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StartError {
    /// No hardware state was left owned.
    Clean(i32),
    /// Startup or rollback left unresolved hardware state.
    Unresolved(i32),
}

/// Reads the P100 Power Sensors v2.0 / topology tables through the BAR0 PROM window
/// (`0x30_0000 + (offset & !3)`), the same reader `gp100_power::prepare` uses. Reads only.
pub(crate) fn vbios_layout(pci: *mut c_void) -> Result<Layout, gp100_power_sensor::Refusal> {
    let mut read32 = |offset: u32| -> Option<u32> {
        let mut value = 0u32;
        let rc = unsafe { nv_rs_pci_read32(pci, 0x30_0000 + u64::from(offset & !3), &mut value) };
        (rc == 0).then_some(value)
    };
    gp100_power_sensor::parse_layout_from_prom(&mut read32)
}

/// Preflight at GP100 runtime start: parse the P100 INA3221 configuration from the VBIOS and
/// log it with the explicit refusal (no session is started, nothing is written to the GPU).
/// Safe to call on every GP100 runtime start: VBIOS PROM reads only.
#[inline(never)]
pub(crate) fn report_preflight(pci: *mut c_void) {
    match vbios_layout(pci) {
        Ok(layout) => {
            let [s0, s1] = layout.sensors;
            let sensors = u32::from(s0.addr) << 8 | u32::from(s1.addr);
            let board = u32::from(layout.board[0].input) << 8 | u32::from(layout.board[1].input);
            let detail = u32::from(layout.board_offset_ma) << 16 | board;
            unsafe {
                nv_rs_bringup_note(
                    pci,
                    NOTE_GP100_PMU_I2C,
                    u32::from(layout.port) << 16 | sensors,
                );
                nv_rs_bringup_note(pci, NOTE_GP100_PMU_I2C_DETAIL, detail);
                nv_rs_gp100_pmu_i2c_log(pci, 2, u32::from(layout.port), sensors, detail);
            }
        }
        Err(refusal) => unsafe {
            nv_rs_bringup_note(pci, NOTE_GP100_PMU_I2C, 0x8000_0000 | refusal.code());
            nv_rs_gp100_pmu_i2c_log(pci, 1, refusal.code(), 0, 0);
        },
    }
}

/// Placeholder for the GP100 LS PMU I2C session: the interface shape of
/// `gp104_pmu_i2c::Session` (`start` / `poll_power_mw` / `stop`), refused on GP100 until the
/// RTOS serving mode and the firmware I2C surface offset are verified on hardware.
pub(crate) struct Session {
    layout: Layout,
}

impl Session {
    /// Always refuses on GP100 today: parses the VBIOS layout (read only), logs the refusal and
    /// returns `Clean(-95)` without touching the GPU.
    #[inline(never)]
    pub(crate) fn start(pci: *mut c_void) -> Result<Self, StartError> {
        match vbios_layout(pci) {
            Ok(layout) => {
                unsafe {
                    nv_rs_bringup_note(
                        pci,
                        NOTE_GP100_PMU_I2C,
                        0x4000_0000 | u32::from(layout.port),
                    );
                    nv_rs_gp100_pmu_i2c_log(pci, 3, 95, u32::from(layout.port), 0);
                }
                Err(StartError::Clean(-95))
            }
            Err(refusal) => {
                unsafe {
                    nv_rs_bringup_note(pci, NOTE_GP100_PMU_I2C, 0x8000_0000 | refusal.code());
                    nv_rs_gp100_pmu_i2c_log(pci, 1, refusal.code(), 0, 0);
                }
                Err(StartError::Clean(-95))
            }
        }
    }

    /// No GP100 LS PMU session runs in this slice.
    pub(crate) fn poll_power_mw(&mut self, _layout: &Layout) -> Option<u32> {
        let _ = self.layout;
        None
    }

    /// Nothing was started, so nothing is stopped.
    pub(crate) fn stop(self) -> Result<(), i32> {
        let _ = self.layout;
        Ok(())
    }
}
