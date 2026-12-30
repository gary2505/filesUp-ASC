use windows::{
    core::HSTRING,
    ApplicationModel::Package,
    Management::Deployment::PackageManager,
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};

struct Apartment;

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

pub(crate) fn visit_user_packages(
    mut visit: impl FnMut(Package) -> bool,
) -> windows::core::Result<()> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let _apartment = Apartment;
    let packages = PackageManager::new()?
        .FindPackagesByUserSecurityId(&HSTRING::new())?
        .First()?;
    while packages.HasCurrent()? {
        if let Ok(package) = packages.Current() {
            if !visit(package) {
                break;
            }
        }
        if !packages.MoveNext()? {
            break;
        }
    }
    Ok(())
}
