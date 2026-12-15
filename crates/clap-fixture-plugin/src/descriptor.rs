//! Plugin identity and parameter tables: what the fixture plugins claim
//! to be (descriptors, feature list, parameter specs) as opposed to how
//! they process audio, which lives in the crate root beside the ABI
//! entry points. Split out of `lib.rs` so each file stays one cohesive
//! reason to change (workspace source budget); the items are re-exported
//! to the crate root, so behaviour and the exported ABI are unchanged.

use std::ffi::c_char;

use clap_sys::ext::params::{
    CLAP_PARAM_IS_AUTOMATABLE, CLAP_PARAM_IS_BYPASS, CLAP_PARAM_IS_ENUM, CLAP_PARAM_IS_STEPPED,
};
use clap_sys::plugin::clap_plugin_descriptor;
use clap_sys::version::CLAP_VERSION;

use super::{
    FAULTY_ID, FEATURE_AUDIO_EFFECT, FEATURE_STEREO, FIXTURE_VERSION, GAIN_ID, TRIM_ID, URL, VENDOR,
};

/// A NUL-terminated byte string a descriptor or table can point at.
macro_rules! cstr {
    ($s:literal) => {
        concat!($s, "\0").as_bytes()
    };
}

#[repr(transparent)]
struct FeatureList([*const c_char; 3]);

// Safety: a fixed table of pointers to `'static` byte strings.
unsafe impl Sync for FeatureList {}

static FEATURES: FeatureList = FeatureList([
    FEATURE_AUDIO_EFFECT.as_ptr() as *const c_char,
    FEATURE_STEREO.as_ptr() as *const c_char,
    std::ptr::null(),
]);

// ── Parameters ──────────────────────────────────────────────────────────────

/// The most parameters either fixture plugin declares; instance storage is a
/// fixed array so the audio thread never allocates.
pub(crate) const MAX_PARAMS: usize = 4;

pub(crate) struct ParamSpec {
    pub(crate) id: u32,
    pub(crate) name: &'static str,
    /// CLAP's grouping path. Used by hosts to group controls.
    pub(crate) module: &'static str,
    pub(crate) min: f64,
    pub(crate) max: f64,
    pub(crate) default: f64,
    pub(crate) flags: u32,
    /// Names for a stepped or enumerated parameter, in value order from `min`.
    pub(crate) labels: &'static [&'static str],
}

pub(crate) static GAIN_PARAMS: [ParamSpec; 4] = [
    ParamSpec {
        id: 0,
        name: "Gain",
        module: "main",
        min: -24.0,
        max: 24.0,
        default: 0.0,
        flags: CLAP_PARAM_IS_AUTOMATABLE,
        labels: &[],
    },
    ParamSpec {
        id: 1,
        name: "Mix",
        module: "main",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        flags: CLAP_PARAM_IS_AUTOMATABLE,
        labels: &[],
    },
    ParamSpec {
        id: 2,
        name: "Mode",
        module: "main",
        min: 0.0,
        max: 2.0,
        default: 0.0,
        flags: CLAP_PARAM_IS_AUTOMATABLE | CLAP_PARAM_IS_STEPPED | CLAP_PARAM_IS_ENUM,
        labels: &["Clean", "Inverted", "Silent"],
    },
    ParamSpec {
        id: 3,
        name: "Bypass",
        module: "main",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        flags: CLAP_PARAM_IS_BYPASS | CLAP_PARAM_IS_STEPPED,
        labels: &["Off", "On"],
    },
];

pub(crate) static TRIM_PARAMS: [ParamSpec; 3] = [
    ParamSpec {
        id: 0,
        name: "Input Trim",
        module: "input",
        min: -24.0,
        max: 24.0,
        default: 0.0,
        flags: CLAP_PARAM_IS_AUTOMATABLE,
        labels: &[],
    },
    ParamSpec {
        id: 1,
        name: "Output Trim",
        module: "output",
        min: -24.0,
        max: 24.0,
        default: 0.0,
        flags: CLAP_PARAM_IS_AUTOMATABLE,
        labels: &[],
    },
    ParamSpec {
        id: 2,
        name: "Bypass",
        module: "output",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        flags: CLAP_PARAM_IS_BYPASS | CLAP_PARAM_IS_STEPPED,
        labels: &["Off", "On"],
    },
];

/// The failing plugin has one control: arm the failure.
pub(crate) static FAULTY_PARAMS: [ParamSpec; 1] = [ParamSpec {
    id: 0,
    name: "Fail",
    module: "main",
    min: 0.0,
    max: 1.0,
    default: 0.0,
    flags: CLAP_PARAM_IS_AUTOMATABLE | CLAP_PARAM_IS_STEPPED,
    labels: &["Off", "On"],
}];

// ── Plugin identity ─────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Gain = 0,
    Trim = 1,
    Faulty = 2,
}

impl Kind {
    pub(crate) fn specs(self) -> &'static [ParamSpec] {
        match self {
            Kind::Gain => &GAIN_PARAMS,
            Kind::Trim => &TRIM_PARAMS,
            Kind::Faulty => &FAULTY_PARAMS,
        }
    }

    pub(crate) fn descriptor(self) -> *const clap_plugin_descriptor {
        match self {
            Kind::Gain => &GAIN_DESC,
            Kind::Trim => &TRIM_DESC,
            Kind::Faulty => &FAULTY_DESC,
        }
    }

    pub(crate) fn from_id(id: &str) -> Option<Self> {
        if id == bare_text(GAIN_ID) {
            Some(Kind::Gain)
        } else if id == bare_text(TRIM_ID) {
            Some(Kind::Trim)
        } else if id == bare_text(FAULTY_ID) {
            Some(Kind::Faulty)
        } else {
            None
        }
    }

    pub(crate) fn from_index(index: u32) -> Option<Self> {
        match index {
            0 => Some(Kind::Gain),
            1 => Some(Kind::Trim),
            2 => Some(Kind::Faulty),
            _ => None,
        }
    }
}

/// The text of a NUL-terminated byte string, without its terminator.
fn bare_text(bytes: &'static [u8]) -> &'static str {
    std::str::from_utf8(&bytes[..bytes.len().saturating_sub(1)]).unwrap_or("")
}

pub(crate) static GAIN_DESC: clap_plugin_descriptor = clap_plugin_descriptor {
    clap_version: CLAP_VERSION,
    id: GAIN_ID.as_ptr() as *const c_char,
    name: cstr!("Fixture Gain").as_ptr() as *const c_char,
    vendor: VENDOR.as_ptr() as *const c_char,
    url: URL.as_ptr() as *const c_char,
    manual_url: std::ptr::null(),
    support_url: std::ptr::null(),
    version: FIXTURE_VERSION.as_ptr() as *const c_char,
    description: cstr!("A test fixture: stereo gain with a dry/wet blend.").as_ptr()
        as *const c_char,
    features: FEATURES.0.as_ptr(),
};

pub(crate) static TRIM_DESC: clap_plugin_descriptor = clap_plugin_descriptor {
    clap_version: CLAP_VERSION,
    id: TRIM_ID.as_ptr() as *const c_char,
    name: cstr!("Fixture Trim").as_ptr() as *const c_char,
    vendor: VENDOR.as_ptr() as *const c_char,
    url: URL.as_ptr() as *const c_char,
    manual_url: std::ptr::null(),
    support_url: std::ptr::null(),
    version: FIXTURE_VERSION.as_ptr() as *const c_char,
    description: cstr!("A test fixture: input and output trim.").as_ptr() as *const c_char,
    features: FEATURES.0.as_ptr(),
};

pub(crate) static FAULTY_DESC: clap_plugin_descriptor = clap_plugin_descriptor {
    clap_version: CLAP_VERSION,
    id: FAULTY_ID.as_ptr() as *const c_char,
    name: cstr!("Fixture Faulty").as_ptr() as *const c_char,
    vendor: VENDOR.as_ptr() as *const c_char,
    url: URL.as_ptr() as *const c_char,
    manual_url: std::ptr::null(),
    support_url: std::ptr::null(),
    version: FIXTURE_VERSION.as_ptr() as *const c_char,
    description: cstr!("A test fixture: passes audio through until armed, then fails mid-block.")
        .as_ptr() as *const c_char,
    features: FEATURES.0.as_ptr(),
};
