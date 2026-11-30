// Applies the remembered theme before the page is painted, so a dark window does not flash
// white when it opens. It is a separate blocking script because the security policy (CSP)
// does not allow inline ones. usePreferences.ts takes over from here: same storage key.
try {
  const theme = localStorage.getItem("outmark.theme");
  if (theme === "light" || theme === "dark") document.documentElement.dataset.theme = theme;
} catch {
  // no storage: the system theme is used
}
