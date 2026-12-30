#![cfg(any(windows, all(target_os = "linux", target_env = "gnu")))]

fn verify(input: &[u8], expected: &str) {
    let digest = ck_pal::sha256(input).expect("fingerprint provider required for vector suite");
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(hex, expected);
}

#[test]
fn published_empty_and_abc_vectors() {
    verify(
        b"",
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
    );
    verify(
        b"abc",
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    );
}

#[test]
fn block_boundary_and_multiblock_vectors() {
    let data: Vec<u8> = (0..128).collect();
    for (size, expected) in [
        (
            63,
            "29af2686fd53374a36b0846694cc342177e428d1647515f078784d69cdb9e488",
        ),
        (
            64,
            "fdeab9acf3710362bd2658cdc9a29e8f9c757fcf9811603a8c447cd1d9151108",
        ),
        (
            65,
            "4bfd2c8b6f1eec7a2afeb48b934ee4b2694182027e6d0fc075074f2fabb31781",
        ),
        (
            128,
            "471fb943aa23c511f6f72f8d1652d9c880cfa392ad80503120547703e56a2be5",
        ),
    ] {
        verify(&data[..size], expected);
    }
}
