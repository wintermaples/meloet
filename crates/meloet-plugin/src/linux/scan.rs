//! Stamps of bundles made of what only Linux files have here: a folder nobody may read, a
//! link.

use meloet_testkit::temp_dir;

use crate::BundleStamp;

#[test]
fn what_cannot_be_read_inside_a_bundle_is_left_out_of_its_stamp() {
    use std::os::unix::fs::PermissionsExt;
    if meloet_os::user::id() == 0 {
        eprintln!("skipped: root reads a folder nobody may read");
        return;
    }
    let dir = temp_dir("stamp-unreadable");
    let bundle = dir.join("Thing.lv2");
    std::fs::create_dir_all(bundle.join("closed")).unwrap();
    std::fs::write(bundle.join("closed/inside.ttl"), [0u8; 7]).unwrap();
    std::fs::write(bundle.join("Thing.so"), [0u8; 100]).unwrap();
    let closed = bundle.join("closed");
    std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o000)).unwrap();
    let first = BundleStamp::read(&bundle);
    let second = BundleStamp::read(&bundle);
    std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o755)).unwrap();
    let first = first.unwrap();
    assert_eq!(first.size, 100);
    assert_eq!(second.unwrap(), first);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_bundle_that_is_a_link_is_stamped_by_what_it_points_to() {
    let dir = temp_dir("stamp-link");
    let target = dir.join("elsewhere/Thing.vst3");
    std::fs::create_dir_all(target.join("Contents")).unwrap();
    std::fs::write(target.join("Contents/Thing.so"), [0u8; 100]).unwrap();
    let link = dir.join("Thing.vst3");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let first = BundleStamp::read(&link).unwrap();
    assert_eq!(first.size, 100);
    std::fs::write(target.join("Contents/Thing.so"), [0u8; 101]).unwrap();
    assert_ne!(BundleStamp::read(&link).unwrap(), first);
    // Pointing nowhere, it cannot be read.
    std::fs::remove_dir_all(&target).unwrap();
    assert!(BundleStamp::read(&link).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}
