// Applies the remembered theme before the page is painted, so a dark window does not flash
// white when it opens. It is a separate blocking script because the security policy (CSP)
// does not allow inline ones. usePreferences.ts takes over from here: same storage key.
try {
  // Light unless "dark" or "system" was chosen: the same rule as loadThemePref.
  const theme = localStorage.getItem("outmark.theme");
  if (theme !== "system") document.documentElement.dataset.theme = theme === "dark" ? "dark" : "light";
} catch {
  document.documentElement.dataset.theme = "light";
}
