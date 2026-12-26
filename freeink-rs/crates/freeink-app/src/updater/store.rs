//! Updates of the app from the Microsoft Store: it only asks the Store and opens its page there.
//! GitHub has new versions days before the Store, so it is not asked.

/// Whether the Store has a newer version for this computer.
#[cfg(windows)]
pub fn has_update() -> Result<bool, String> {
    use windows::Services::Store::StoreContext;
    let updates = || {
        StoreContext::GetDefault()?
            .GetAppAndOptionalStorePackageUpdatesAsync()?
            .get()?
            .Size()
    };
    match updates() {
        Ok(count) => Ok(count > 0),
        Err(e) => Err(e.message()),
    }
}

#[cfg(not(windows))]
pub fn has_update() -> Result<bool, String> {
    Ok(false)
}

/// The page of FreeInk in the Store, which has the button to update.
pub fn page() -> String {
    // shortcut: Microsoft prefers the product ID, which an app only gets once it is in the Store.
    #[cfg(windows)]
    if let Ok(name) = windows::ApplicationModel::Package::Current()
        .and_then(|package| package.Id())
        .and_then(|id| id.FamilyName())
    {
        return format!("ms-windows-store://pdp/?PFN={name}");
    }
    "ms-windows-store://downloadsandupdates".into()
}
