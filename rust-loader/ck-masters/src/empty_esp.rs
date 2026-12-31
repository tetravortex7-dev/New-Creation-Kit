use std::collections::BTreeMap;

use ck_format::{
    HedrFields, RecordHeader, FOURCC_DATA, FOURCC_HEDR, FOURCC_MAST, FOURCC_TES4, HEDR_DATA_SIZE,
    MASTER_DATA_SIZE, RECORD_HEADER_SIZE, SUBRECORD_HEADER_SIZE, TES4_MIN_PAYLOAD_SIZE,
};

use crate::{
    parse_plugin_key, NameError, NamePolicyVersion, PluginExtension, PluginKey,
    DEFAULT_MAX_MASTERS_PER_PLUGIN,
};

pub const MAX_NAME_BYTES: usize = 255;

#[derive(Debug, Clone, Copy)]
pub struct Master<'a> {
    pub name: &'a str,
    pub data: u64,
}

#[derive(Debug, Clone, Copy)]
pub struct EmptyEsp<'a> {
    pub destination: &'a str,
    pub internal_version: u16,
    pub version_bits: u32,
    pub next_form_id: u32,
    pub masters: &'a [Master<'a>],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Identity {
    Destination,
    Master(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    UnsupportedInternalVersion,
    UnsupportedHedrVersion,
    UnsupportedNextFormId,
    TooManyMasters,
    NameTooLong(Identity),
    InvalidName(Identity, NameError),
    AmbiguousName(Identity),
    UnsupportedExtension(Identity),
    SelfMaster(usize),
    DuplicateMaster { first: usize, duplicate: usize },
    SizeOverflow,
    OutputLimit { required: usize, limit: usize },
    ReservationFailed,
}

fn identity(name: &str, at: Identity) -> Result<PluginKey, Error> {
    if name.len() > MAX_NAME_BYTES {
        return Err(Error::NameTooLong(at));
    }
    let key = parse_plugin_key(name.as_bytes(), NamePolicyVersion::AsciiCaseInsensitiveV1)
        .map_err(|cause| Error::InvalidName(at, cause))?;
    match (at, key.extension()) {
        (_, PluginExtension::Esp)
        | (Identity::Master(_), PluginExtension::Esm | PluginExtension::Esl) => {}
        _ => return Err(Error::UnsupportedExtension(at)),
    }
    let stem = &name[..name.len() - 4];
    if stem.starts_with([' ', '.'])
        || stem.ends_with([' ', '.'])
        || stem.contains(['<', '>', '"', '|', '?', '*'])
    {
        return Err(Error::AmbiguousName(at));
    }
    Ok(key)
}

impl EmptyEsp<'_> {
    pub fn serialize(&self, max_bytes: usize) -> Result<Vec<u8>, Error> {
        if self.internal_version != 131 {
            return Err(Error::UnsupportedInternalVersion);
        }
        if self.version_bits != 1.0f32.to_bits() {
            return Err(Error::UnsupportedHedrVersion);
        }
        if self.next_form_id != 0x800 {
            return Err(Error::UnsupportedNextFormId);
        }
        if self.masters.len() > DEFAULT_MAX_MASTERS_PER_PLUGIN {
            return Err(Error::TooManyMasters);
        }
        let destination = identity(self.destination, Identity::Destination)?;
        let mut seen = BTreeMap::new();
        let mut payload = TES4_MIN_PAYLOAD_SIZE as usize;
        for (index, master) in self.masters.iter().enumerate() {
            let key = identity(master.name, Identity::Master(index))?;
            if key == destination {
                return Err(Error::SelfMaster(index));
            }
            if let Some(first) = seen.insert(key, index) {
                return Err(Error::DuplicateMaster {
                    first,
                    duplicate: index,
                });
            }
            let framing = 2 * SUBRECORD_HEADER_SIZE + MASTER_DATA_SIZE;
            payload = payload
                .checked_add(framing as usize + master.name.len() + 1)
                .ok_or(Error::SizeOverflow)?;
        }
        let data_size = u32::try_from(payload).map_err(|_| Error::SizeOverflow)?;
        let required = payload
            .checked_add(RECORD_HEADER_SIZE as usize)
            .ok_or(Error::SizeOverflow)?;
        if required > max_bytes {
            return Err(Error::OutputLimit {
                required,
                limit: max_bytes,
            });
        }
        let mut out = Vec::new();
        out.try_reserve_exact(required)
            .map_err(|_| Error::ReservationFailed)?;
        RecordHeader {
            record_type: FOURCC_TES4,
            data_size,
            flags: 0,
            form_id: 0,
            timestamp: 0,
            version_control_info: 0,
            internal_version: self.internal_version,
            unknown: 0,
        }
        .write_to(&mut out);
        out.extend_from_slice(&FOURCC_HEDR.0);
        out.extend_from_slice(&HEDR_DATA_SIZE.to_le_bytes());
        HedrFields {
            version_bits: self.version_bits,
            num_records: 0,
            next_form_id: self.next_form_id,
        }
        .write_to(&mut out);
        for master in self.masters {
            out.extend_from_slice(&FOURCC_MAST.0);
            out.extend_from_slice(&((master.name.len() + 1) as u16).to_le_bytes());
            out.extend_from_slice(master.name.as_bytes());
            out.push(0);
            out.extend_from_slice(&FOURCC_DATA.0);
            out.extend_from_slice(&(MASTER_DATA_SIZE as u16).to_le_bytes());
            out.extend_from_slice(&master.data.to_le_bytes());
        }
        debug_assert_eq!(out.len(), required);
        Ok(out)
    }
}
