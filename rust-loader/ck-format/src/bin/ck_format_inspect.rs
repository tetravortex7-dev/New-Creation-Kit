#![forbid(unsafe_code)]

use std::env;
use std::fs;
use std::process;

use ck_format::{verify_roundtrip, Limits, SubrecordPolicy};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut policy = SubrecordPolicy::Strict;
    let mut path_arg: Option<String> = None;

    for arg in args {
        if arg == "--allow-opaque" {
            policy = SubrecordPolicy::AllowOpaque;
        } else if arg == "--deferred" {
            policy = SubrecordPolicy::Deferred;
        } else if path_arg.is_none() {
            path_arg = Some(arg);
        } else {
            eprintln!("usage: ck_format_inspect [--allow-opaque|--deferred] <plugin_path>");
            process::exit(2);
        }
    }

    let Some(path) = path_arg else {
        eprintln!("usage: ck_format_inspect [--allow-opaque|--deferred] <plugin_path>");
        process::exit(2);
    };

    let bytes = match fs::read(&path) {
        Ok(b) => b,
        Err(err) => {
            eprintln!("read_error path={} err={}", path, err);
            process::exit(3);
        }
    };

    match verify_roundtrip(&bytes, Limits::load_lab_default(), policy) {
        Ok(report) => {
            let s = &report.summary;
            println!(
                "status=Ok input_bytes={} records={} groups={} compressed={} compressed_stream_bytes={} declared_decoded_bytes={} max_depth={} masters={} subrecords={} xxxx={} opaque={} unknown_groups={} flags=0x{:08x} unknown_tes4_flags=0x{:08x} hedr_ver_bits=0x{:08x} hedr_num_records={} hedr_next_form_id=0x{:08x} roundtrip=exact",
                s.input_bytes,
                s.record_count,
                s.group_count,
                s.compressed_record_count,
                s.total_compressed_stream_bytes,
                s.total_declared_decoded_bytes,
                s.max_group_depth_seen,
                s.tes4.masters.len(),
                report.subrecords_emitted,
                report.xxxx_markers_emitted,
                s.opaque_record_count,
                s.unknown_group_type_count,
                s.tes4.header.flags,
                s.tes4.unknown_flag_bits(),
                s.tes4.hedr.version_bits,
                s.tes4.hedr.num_records,
                s.tes4.hedr.next_form_id,
            );
        }
        Err(err) => {
            eprintln!("status=Err err={}", err);
            process::exit(1);
        }
    }
}
