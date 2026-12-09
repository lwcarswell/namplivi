//! The texts ship-shape says under Windows, written here so that they reach Namplivi's template and
//! catalogues: ship-shape reads its translations from the application's catalogue and ships none.
//! Its texts for the other systems stay out. Their English is ship-shape's, word for word, with its
//! `%s`: a text changed here is a text it no longer finds.

use crate::text::t;

/// Every text, in the order of ship-shape's sources: its dialogs, its question to the releases, its
/// download and verification, its installation step.
pub fn of_windows() -> [String; 35] {
    [
        t("Update to %s"),
        t("A new version of %s is available. Here's what's new:"),
        t("&Yes"),
        t("&No"),
        t("No release notes provided."),
        t("%s Update"),
        t("Downloading update..."),
        t("Error"),
        t("Update Ready"),
        t("No updates available."),
        t("No updates available. Latest version: %s"),
        t("Info"),
        t("Security verification failed. The update might have been tampered with: %s"),
        t("Security Error"),
        t("The update server returned HTTP error %s."),
        t("Could not reach the update server: %s"),
        t("Update cancelled."),
        t("Current version is not a valid semver."),
        t("No release has a valid semver tag."),
        t("Latest release tag is not a valid semver."),
        t("Failed to parse release JSON"),
        t("Latest release does not include downloadable assets."),
        t("Update is available but no matching download asset or signature was found."),
        t("Invalid public key"),
        t("Failed to read signature"),
        t("Invalid signature"),
        t("Failed to create file"),
        t("Failed to write file"),
        t("Failed to read file for verification"),
        t("Signature verification failed"),
        t("Failed to rename verified file"),
        t("Failed to determine exe path"),
        t("Failed to get exe directory"),
        t("Failed to get current exe path"),
        t("Failed to launch update script"),
    ]
}
