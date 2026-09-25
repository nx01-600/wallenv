//! Windows Hello gate (PIN, fingerprint or face) shown when the app opens.

use windows::Security::Credentials::UI::{
    UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::IUserConsentVerifierInterop;
use windows_core::HSTRING;
use windows_future::IAsyncOperation;

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Verified,
    /// Hello is not set up on this PC: the vault stays protected by DPAPI only.
    Unavailable,
    Canceled,
    Failed,
}

/// Blocks until the user answers the prompt. Call it off the UI thread.
pub fn verify(hwnd: isize, message: &str) -> Outcome {
    match try_verify(hwnd, message) {
        Ok(outcome) => outcome,
        Err(_) => Outcome::Failed,
    }
}

fn try_verify(hwnd: isize, message: &str) -> windows_core::Result<Outcome> {
    let availability = UserConsentVerifier::CheckAvailabilityAsync()?.join()?;
    if availability != UserConsentVerifierAvailability::Available {
        return Ok(Outcome::Unavailable);
    }
    let interop = windows_core::factory::<UserConsentVerifier, IUserConsentVerifierInterop>()?;
    let operation: IAsyncOperation<UserConsentVerificationResult> =
        unsafe { interop.RequestVerificationForWindowAsync(HWND(hwnd as _), &HSTRING::from(message))? };
    Ok(match operation.join()? {
        UserConsentVerificationResult::Verified => Outcome::Verified,
        UserConsentVerificationResult::Canceled => Outcome::Canceled,
        UserConsentVerificationResult::DeviceNotPresent
        | UserConsentVerificationResult::NotConfiguredForUser
        | UserConsentVerificationResult::DisabledByPolicy => {
            Outcome::Unavailable
        }
        _ => Outcome::Failed,
    })
}
