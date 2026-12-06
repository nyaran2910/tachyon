/** Light/dark always follows the system (an explicit "light"/"dark" in config.json still wins). */
export function applyTheme(theme?: string) {
  const mq = window.matchMedia("(prefers-color-scheme: dark)");
  const set = () => {
    const dark = theme === "dark" || (theme !== "light" && mq.matches);
    document.documentElement.classList.toggle("dark", dark);
  };
  set();
  mq.onchange = set;
}
