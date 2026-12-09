import htmx from "htmx.org";
import confetti from "canvas-confetti";

declare global {
  interface Window {
    htmx: typeof htmx;
    cercToast: (message: string, variant?: "success" | "error" | "info") => void;
    toggleTheme: () => void;
    toggleSidebar: () => void;
    toggleZenMode: () => void;
    triggerConfetti: () => void;
  }
}

window.htmx = htmx;

export function showToast(
  message: string,
  variant: "success" | "error" | "info" = "info",
): void {
  const container = document.getElementById("toast-container");
  if (!container) return;

  const toast = document.createElement("div");
  const variantClasses =
    variant === "error"
      ? "border-destructive/40 bg-destructive text-destructive-foreground"
      : variant === "success"
        ? "border-emerald-500/30 bg-card text-card-foreground"
        : "border-border bg-card text-card-foreground";

  toast.className = `pointer-events-auto flex items-center gap-2 rounded-lg border px-4 py-3 text-sm shadow-lg transition-all ${variantClasses}`;
  toast.textContent = message;

  container.appendChild(toast);
  window.setTimeout(() => {
    toast.classList.add("opacity-0");
    window.setTimeout(() => toast.remove(), 250);
  }, 4000);
}

export function triggerConfetti(): void {
  confetti({
    particleCount: 80,
    spread: 70,
    origin: { y: 0.6 },
  });
}

function applyTheme(next: "light" | "dark"): void {
  document.documentElement.classList.toggle("dark", next === "dark");
  localStorage.setItem("theme", next);
}

export function toggleTheme(): void {
  const isDark = document.documentElement.classList.contains("dark");
  const next: "light" | "dark" = isDark ? "light" : "dark";
  const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  if (!("startViewTransition" in document) || reducedMotion) {
    applyTheme(next);
    return;
  }

  const x = window.innerWidth / 2;
  const y = window.innerHeight / 2;
  const endRadius = Math.hypot(
    Math.max(x, window.innerWidth - x),
    Math.max(y, window.innerHeight - y),
  );

  const transition = (document as Document & {
    startViewTransition: (cb: () => void) => { ready: Promise<void> };
  }).startViewTransition(() => {
    applyTheme(next);
  });

  transition.ready.then(() => {
    const start = `circle(0px at ${x}px ${y}px)`;
    const end = `circle(${endRadius}px at ${x}px ${y}px)`;
    document.documentElement.animate(
      { clipPath: isDark ? [start, end] : [end, start] },
      {
        duration: 500,
        easing: "ease-in-out",
        pseudoElement: isDark ? "::view-transition-new(root)" : "::view-transition-old(root)",
      },
    );
  });
}

export function toggleSidebar(): void {
  const sidebar = document.getElementById("app-sidebar");
  if (!sidebar) return;
  sidebar.classList.toggle("-translate-x-full");
  sidebar.classList.toggle("md:hidden");
}

export function toggleZenMode(): void {
  const aside = document.getElementById("learn-sidebar");
  const openBtn = document.getElementById("zen-open-btn");
  if (!aside) return;
  const isHidden = aside.classList.toggle("w-0");
  aside.classList.toggle("opacity-0", isHidden);
  aside.classList.toggle("border-none", isHidden);
  aside.classList.toggle("w-80", !isHidden);
  aside.classList.toggle("opacity-100", !isHidden);
  if (openBtn) {
    openBtn.classList.toggle("hidden", !isHidden);
  }
}

window.cercToast = showToast;
window.toggleTheme = toggleTheme;
window.toggleSidebar = toggleSidebar;
window.toggleZenMode = toggleZenMode;
window.triggerConfetti = triggerConfetti;

document.body.addEventListener("showToast", (evt: Event) => {
  const detail = (evt as CustomEvent<{ message?: string; variant?: "success" | "error" | "info" }>).detail;
  if (detail?.message) {
    showToast(detail.message, detail.variant ?? "info");
  }
});

document.body.addEventListener("confetti", () => {
  triggerConfetti();
});
