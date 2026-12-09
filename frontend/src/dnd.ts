import Sortable from "sortablejs";

type CourseType = "CORE" | "ELECTIVE";

function toast(message: string, variant: "success" | "error" | "info" = "info"): void {
  if (typeof window.cercToast === "function") {
    window.cercToast(message, variant);
  }
}

async function postJson(url: string, payload: unknown): Promise<boolean> {
  const res = await fetch(url, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(payload),
  });
  if (!res.ok) {
    const data = (await res.json().catch(() => ({}))) as { error?: string; message?: string };
    toast(data.error || data.message || "Request failed", "error");
    return false;
  }
  return true;
}

function mountCourseDnd(root: HTMLElement): void {
  if (root.dataset.dndMounted === "true") return;
  root.dataset.dndMounted = "true";

  const courseId = root.dataset.courseId ?? "";
  const reorderChaptersUrl =
    root.dataset.reorderChaptersUrl || `/admin/courses/${courseId}/chapters/reorder`;

  const chapterList = root.querySelector<HTMLElement>("[data-chapter-list]");
  if (chapterList) {
    Sortable.create(chapterList, {
      handle: "[data-drag-handle]",
      animation: 150,
      ghostClass: "opacity-50",
      onEnd: async () => {
        const chapters = Array.from(
          chapterList.querySelectorAll<HTMLElement>(":scope > [data-chapter-id]"),
        ).map((el, index) => ({
          id: el.dataset.chapterId ?? "",
          position: index + 1,
        }));

        if (chapters.length === 0) return;
        const ok = await postJson(reorderChaptersUrl, { chapters });
        if (ok) {
          toast("Chapters reordered successfully", "success");
        }
      },
    });
  }

  root.querySelectorAll<HTMLElement>("[data-lesson-list]").forEach((lessonList) => {
    const chapterId = lessonList.dataset.chapterId ?? "";
    const reorderLessonsUrl =
      lessonList.dataset.reorderLessonsUrl ||
      `/admin/courses/${courseId}/chapters/${chapterId}/lessons/reorder`;

    Sortable.create(lessonList, {
      group: `lessons-${chapterId}`,
      handle: "[data-drag-handle]",
      animation: 150,
      ghostClass: "opacity-50",
      onEnd: async () => {
        const lessons = Array.from(
          lessonList.querySelectorAll<HTMLElement>(":scope > [data-lesson-id]"),
        ).map((el, index) => ({
          id: el.dataset.lessonId ?? "",
          position: index + 1,
        }));

        if (lessons.length === 0) return;
        const ok = await postJson(reorderLessonsUrl, { lessons });
        if (ok) {
          toast("Lessons reordered successfully", "success");
        }
      },
    });
  });
}

function createCanvasItemElement(id: string, title: string, type: CourseType): HTMLElement {
  const item = document.createElement("div");
  item.dataset.courseId = id;
  item.dataset.courseTitle = title;
  item.dataset.courseType = type;
  item.className =
    "flex items-center justify-between gap-3 rounded-lg border bg-card p-3 shadow-xs";

  const left = document.createElement("div");
  left.className = "flex items-center gap-3 min-w-0";

  const handle = document.createElement("button");
  handle.type = "button";
  handle.setAttribute("data-drag-handle", "");
  handle.title = "Drag to reorder";
  handle.className =
    "cursor-grab text-muted-foreground hover:text-foreground active:cursor-grabbing";
  handle.innerHTML =
    '<svg xmlns="http://www.w3.org/2000/svg" class="size-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="9" cy="12" r="1"/><circle cx="9" cy="5" r="1"/><circle cx="9" cy="19" r="1"/><circle cx="15" cy="12" r="1"/><circle cx="15" cy="5" r="1"/><circle cx="15" cy="19" r="1"/></svg>';

  const orderBadge = document.createElement("span");
  orderBadge.setAttribute("data-item-order", "");
  orderBadge.className =
    "inline-flex size-6 items-center justify-center rounded-full bg-muted text-xs font-medium text-muted-foreground";
  orderBadge.textContent = "1";

  const titleEl = document.createElement("span");
  titleEl.className = "truncate text-sm font-medium text-foreground";
  titleEl.textContent = title;

  left.append(handle, orderBadge, titleEl);

  const right = document.createElement("div");
  right.className = "flex items-center gap-2 shrink-0";

  const toggleBtn = document.createElement("button");
  toggleBtn.type = "button";
  toggleBtn.setAttribute("data-toggle-type", "");
  toggleBtn.className =
    "rounded-md border px-2.5 py-1 text-xs font-medium transition-colors hover:bg-accent";
  toggleBtn.textContent = type;

  const removeBtn = document.createElement("button");
  removeBtn.type = "button";
  removeBtn.setAttribute("data-remove-course", "");
  removeBtn.title = "Remove from curriculum";
  removeBtn.className =
    "inline-flex size-7 items-center justify-center rounded-md text-muted-foreground hover:bg-destructive/10 hover:text-destructive";
  removeBtn.innerHTML =
    '<svg xmlns="http://www.w3.org/2000/svg" class="size-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></svg>';

  right.append(toggleBtn, removeBtn);
  item.append(left, right);
  return item;
}

function createPoolItemElement(id: string, title: string): HTMLElement {
  const item = document.createElement("div");
  item.dataset.courseId = id;
  item.dataset.courseTitle = title;
  item.className =
    "flex items-center justify-between gap-2 rounded-lg border bg-card p-3 shadow-xs";

  const titleEl = document.createElement("span");
  titleEl.className = "truncate text-sm font-medium text-foreground";
  titleEl.textContent = title;

  const addBtn = document.createElement("button");
  addBtn.type = "button";
  addBtn.setAttribute("data-add-course", "");
  addBtn.title = "Add to curriculum";
  addBtn.className =
    "inline-flex size-7 shrink-0 items-center justify-center rounded-md border bg-background text-foreground hover:bg-accent";
  addBtn.innerHTML =
    '<svg xmlns="http://www.w3.org/2000/svg" class="size-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M5 12h14"/><path d="M12 5v14"/></svg>';

  item.append(titleEl, addBtn);
  return item;
}

function mountCurriculumDnd(root: HTMLElement): void {
  if (root.dataset.dndMounted === "true") return;
  root.dataset.dndMounted = "true";

  const curriculumId = root.dataset.curriculumId ?? "";
  const saveUrl = root.dataset.saveUrl || `/admin/curriculum/${curriculumId}/design`;

  const poolList = root.querySelector<HTMLElement>("[data-pool-list]");
  const canvasList = root.querySelector<HTMLElement>("[data-canvas-list]");
  const searchInput = root.querySelector<HTMLInputElement>("[data-pool-search]");
  const poolCountEl = root.querySelector<HTMLElement>("[data-pool-count]");
  const canvasCountEl = root.querySelector<HTMLElement>("[data-canvas-count]");
  const canvasEmptyEl = root.querySelector<HTMLElement>("[data-canvas-empty]");
  const saveBtn = root.querySelector<HTMLButtonElement>("[data-save-structure]");

  if (!poolList || !canvasList) return;

  function syncCountsAndOrders(): void {
    const canvasItems = Array.from(
      canvasList!.querySelectorAll<HTMLElement>(":scope > [data-course-id]"),
    );
    const poolItems = Array.from(
      poolList!.querySelectorAll<HTMLElement>(":scope > [data-course-id]"),
    );

    canvasItems.forEach((el, idx) => {
      const orderEl = el.querySelector<HTMLElement>("[data-item-order]");
      if (orderEl) orderEl.textContent = String(idx + 1);
    });

    if (poolCountEl) poolCountEl.textContent = String(poolItems.length);
    if (canvasCountEl) canvasCountEl.textContent = `${canvasItems.length} Items`;
    if (canvasEmptyEl) canvasEmptyEl.classList.toggle("hidden", canvasItems.length > 0);
    if (saveBtn) saveBtn.disabled = canvasItems.length === 0;
  }

  function applySearchFilter(): void {
    const query = (searchInput?.value ?? "").trim().toLowerCase();
    poolList!.querySelectorAll<HTMLElement>(":scope > [data-course-id]").forEach((item) => {
      const title = (item.dataset.courseTitle ?? item.textContent ?? "").toLowerCase();
      item.classList.toggle("hidden", query.length > 0 && !title.includes(query));
    });
  }

  Sortable.create(canvasList, {
    handle: "[data-drag-handle]",
    animation: 150,
    ghostClass: "opacity-50",
    onEnd: syncCountsAndOrders,
  });

  searchInput?.addEventListener("input", applySearchFilter);

  poolList.addEventListener("click", (evt) => {
    const addBtn = (evt.target as HTMLElement).closest("[data-add-course]");
    if (!addBtn) return;

    const poolItem = addBtn.closest<HTMLElement>("[data-course-id]");
    if (!poolItem) return;

    const id = poolItem.dataset.courseId ?? "";
    const title = poolItem.dataset.courseTitle ?? poolItem.textContent?.trim() ?? "";
    poolItem.remove();

    canvasList.appendChild(createCanvasItemElement(id, title, "CORE"));
    syncCountsAndOrders();
    applySearchFilter();
  });

  canvasList.addEventListener("click", (evt) => {
    const target = evt.target as HTMLElement;

    const toggleBtn = target.closest<HTMLButtonElement>("[data-toggle-type]");
    if (toggleBtn) {
      const item = toggleBtn.closest<HTMLElement>("[data-course-id]");
      if (!item) return;
      const current: CourseType = item.dataset.courseType === "ELECTIVE" ? "ELECTIVE" : "CORE";
      const next: CourseType = current === "CORE" ? "ELECTIVE" : "CORE";
      item.dataset.courseType = next;
      toggleBtn.textContent = next;
      return;
    }

    const removeBtn = target.closest("[data-remove-course]");
    if (removeBtn) {
      const item = removeBtn.closest<HTMLElement>("[data-course-id]");
      if (!item) return;
      const id = item.dataset.courseId ?? "";
      const title = item.dataset.courseTitle ?? "";
      item.remove();

      poolList.prepend(createPoolItemElement(id, title));
      syncCountsAndOrders();
      applySearchFilter();
    }
  });

  saveBtn?.addEventListener("click", async () => {
    const items = Array.from(
      canvasList.querySelectorAll<HTMLElement>(":scope > [data-course-id]"),
    ).map((el, index) => ({
      courseId: el.dataset.courseId ?? "",
      type: (el.dataset.courseType === "ELECTIVE" ? "ELECTIVE" : "CORE") as CourseType,
      order: index + 1,
    }));

    saveBtn.disabled = true;
    try {
      const ok = await postJson(saveUrl, { items });
      if (ok) {
        toast("Structure saved successfully!", "success");
      }
    } finally {
      syncCountsAndOrders();
    }
  });

  syncCountsAndOrders();
}

export function initDnd(scope: ParentNode = document): void {
  scope.querySelectorAll<HTMLElement>("[data-dnd-course]").forEach(mountCourseDnd);
  scope.querySelectorAll<HTMLElement>("[data-dnd-curriculum]").forEach(mountCurriculumDnd);
}

document.addEventListener("DOMContentLoaded", () => initDnd());
document.body.addEventListener("htmx:afterSwap", (evt: Event) => {
  const detail = (evt as CustomEvent<{ elt?: ParentNode }>).detail;
  initDnd(detail?.elt ?? document);
});
