import {
  BarController,
  BarElement,
  CategoryScale,
  Chart,
  LinearScale,
  Tooltip,
} from "chart.js";

Chart.register(BarController, BarElement, CategoryScale, LinearScale, Tooltip);

interface EnrollmentDataPoint {
  date: string;
  enrollments: number;
}

function resolveChartColor(): string {
  const styles = getComputedStyle(document.documentElement);
  const chartVar = styles.getPropertyValue("--chart-1").trim();
  if (chartVar) return chartVar;
  const primaryVar = styles.getPropertyValue("--primary").trim();
  if (primaryVar) return primaryVar;
  return "#3b82f6";
}

function formatDateLabel(raw: string): string {
  const parsed = new Date(raw);
  if (Number.isNaN(parsed.getTime())) return raw;
  return parsed.toLocaleDateString("en-US", {
    month: "short",
    day: "numeric",
  });
}

function mountEnrollmentChart(root: HTMLElement): void {
  if (root.dataset.chartMounted === "true") return;
  root.dataset.chartMounted = "true";

  const canvas =
    root instanceof HTMLCanvasElement
      ? root
      : root.querySelector<HTMLCanvasElement>("canvas");
  if (!canvas) return;

  const rawJson = root.dataset.chartValues ?? canvas.dataset.chartValues ?? "[]";
  let data: EnrollmentDataPoint[] = [];
  try {
    const parsed = JSON.parse(rawJson);
    if (Array.isArray(parsed)) {
      data = parsed;
    }
  } catch {
    data = [];
  }

  Chart.getChart(canvas)?.destroy();

  const barColor = resolveChartColor();

  new Chart(canvas, {
    type: "bar",
    data: {
      labels: data.map((d) => formatDateLabel(d.date)),
      datasets: [
        {
          label: "Enrollments",
          data: data.map((d) => d.enrollments),
          backgroundColor: barColor,
          borderRadius: 4,
          maxBarThickness: 32,
        },
      ],
    },
    options: {
      responsive: true,
      maintainAspectRatio: false,
      plugins: {
        legend: { display: false },
        tooltip: {
          mode: "index",
          intersect: false,
        },
      },
      scales: {
        x: {
          grid: { display: false },
          border: { display: false },
          ticks: {
            maxRotation: 0,
            autoSkip: true,
            maxTicksLimit: 10,
          },
        },
        y: {
          beginAtZero: true,
          border: { display: false },
          ticks: {
            precision: 0,
          },
        },
      },
    },
  });
}

export function initCharts(scope: ParentNode = document): void {
  scope.querySelectorAll<HTMLElement>("[data-enrollment-chart]").forEach((el) => {
    mountEnrollmentChart(el);
  });
}

document.addEventListener("DOMContentLoaded", () => initCharts());
document.body.addEventListener("htmx:afterSwap", (evt: Event) => {
  const detail = (evt as CustomEvent<{ elt?: ParentNode }>).detail;
  initCharts(detail?.elt ?? document);
});
