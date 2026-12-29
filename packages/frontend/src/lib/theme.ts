import { useEffect } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "./api";

const THEME_KEY = "skillhub-theme";

function getSystemTheme(): "light" | "dark" {
  return window.matchMedia("(prefers-color-scheme: dark)").matches
    ? "dark"
    : "light";
}

export function initTheme() {
  const theme = localStorage.getItem(THEME_KEY);
  applyThemeClass(theme === "dark" || theme === "light" ? theme : getSystemTheme());
}

function applyThemeClass(theme: "light" | "dark") {
  const root = document.documentElement;
  if (theme === "light") {
    root.classList.add("light");
  } else {
    root.classList.remove("light");
  }
}

export function useInitTheme() {
  const { data } = useQuery({
    queryKey: ["config"],
    queryFn: api.getConfig,
    staleTime: Infinity,
  });

  useEffect(() => {
    if (!data) return;
    const preference = data.preferences?.theme ?? "system";
    localStorage.setItem(THEME_KEY, preference);

    if (preference === "system") {
      applyThemeClass(getSystemTheme());
      const mq = window.matchMedia("(prefers-color-scheme: dark)");
      const handler = (e: MediaQueryListEvent) =>
        applyThemeClass(e.matches ? "dark" : "light");
      mq.addEventListener("change", handler);
      return () => mq.removeEventListener("change", handler);
    }

    applyThemeClass(preference);
  }, [data]);
}
