const STORAGE_KEY = "developaa.onboarding.dismissed";

export function hasDismissedOnboarding(): boolean {
  try {
    return window.localStorage.getItem(STORAGE_KEY) === "1";
  } catch {
    // Storage can be unavailable in hardened webviews; show the guide again.
    return false;
  }
}

export function markOnboardingDismissed() {
  try {
    window.localStorage.setItem(STORAGE_KEY, "1");
  } catch {
    // Persistence is best-effort; the in-memory state still dismisses it.
  }
}
