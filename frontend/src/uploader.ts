const MAX_FILE_SIZE = 5 * 1024 * 1024; // 5MB
const ALLOWED_IMAGE_TYPES = new Set([
  "image/jpeg",
  "image/png",
  "image/webp",
  "image/gif",
]);

interface UploaderState {
  uploading: boolean;
  progress: number;
  isDeleting: boolean;
  error: boolean;
  key: string;
  fileName: string;
  objectUrl: string | null;
}

function toast(message: string, variant: "success" | "error" | "info" = "info"): void {
  if (typeof window.cercToast === "function") {
    window.cercToast(message, variant);
  }
}

function constructS3FileUrl(key: string): string {
  if (!key) return "";
  const encodedKey = key.split("/").map(encodeURIComponent).join("/");
  return `/api/s3/file/${encodedKey}`;
}

function resolveTargetInput(root: HTMLElement): HTMLInputElement | null {
  const selector = root.dataset.targetInput;
  if (selector) {
    const found = document.querySelector<HTMLInputElement>(selector);
    if (found) return found;
  }

  const inputName = root.dataset.inputName;
  if (inputName) {
    let hidden = root.querySelector<HTMLInputElement>(`input[type="hidden"][name="${inputName}"]`);
    if (!hidden) {
      hidden = document.createElement("input");
      hidden.type = "hidden";
      hidden.name = inputName;
      root.appendChild(hidden);
    }
    return hidden;
  }

  return null;
}

function syncTargetInput(input: HTMLInputElement | null, value: string): void {
  if (!input) return;
  input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  input.dispatchEvent(new Event("change", { bubbles: true }));
}

function mountUploader(root: HTMLElement): void {
  if (root.dataset.uploaderMounted === "true") return;
  root.dataset.uploaderMounted = "true";

  const targetInput = resolveTargetInput(root);
  const initialKey = (root.dataset.initialKey ?? targetInput?.value ?? "").trim();

  const state: UploaderState = {
    uploading: false,
    progress: 0,
    isDeleting: false,
    error: false,
    key: initialKey,
    fileName: "",
    objectUrl: initialKey ? constructS3FileUrl(initialKey) : null,
  };

  let isDragActive = false;

  const card = document.createElement("div");
  const content = document.createElement("div");
  content.className = "flex items-center justify-center w-full h-full p-4";

  const fileInput = document.createElement("input");
  fileInput.type = "file";
  fileInput.accept = "image/jpeg,image/png,image/webp,image/gif";
  fileInput.className = "hidden";

  card.appendChild(fileInput);
  card.appendChild(content);
  root.appendChild(card);

  function updateCardClass(): void {
    const base =
      "relative border-2 border-dashed rounded-lg transition-colors duration-200 ease-in-out w-full h-64 bg-card";
    const border = isDragActive
      ? "border-primary bg-primary/10 border-solid"
      : "border-border hover:border-primary";
    card.className = `${base} ${border}`;
  }

  function revokeLocalObjectUrl(): void {
    if (state.objectUrl && state.objectUrl.startsWith("blob:")) {
      URL.revokeObjectURL(state.objectUrl);
    }
  }

  function render(): void {
    updateCardClass();
    content.replaceChildren();

    if (state.uploading) {
      const wrap = document.createElement("div");
      wrap.className = "flex flex-col items-center justify-center text-center";

      const pct = document.createElement("p");
      pct.className = "text-lg font-semibold text-foreground";
      pct.textContent = `${state.progress}%`;

      const label = document.createElement("p");
      label.className = "mt-2 text-sm font-medium text-foreground";
      label.textContent = "Uploading ...";

      const name = document.createElement("p");
      name.className = "max-w-xs mt-1 text-xs truncate text-muted-foreground";
      name.textContent = state.fileName;

      wrap.append(pct, label, name);
      content.appendChild(wrap);
      return;
    }

    if (state.error) {
      const wrap = document.createElement("div");
      wrap.className = "text-center";

      const iconWrap = document.createElement("div");
      iconWrap.className =
        "flex items-center justify-center mx-auto mb-4 rounded-full size-12 bg-destructive/20 text-destructive";
      iconWrap.innerHTML =
        '<svg xmlns="http://www.w3.org/2000/svg" class="size-6" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect width="18" height="18" x="3" y="3" rx="2" ry="2"/><circle cx="9" cy="9" r="2"/><path d="m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21"/></svg>';

      const title = document.createElement("p");
      title.className = "text-base font-semibold text-foreground";
      title.textContent = "Upload Failed";

      const sub = document.createElement("p");
      sub.className = "mt-1 text-xs text-muted-foreground";
      sub.textContent = "Something went wrong";

      const retryBtn = document.createElement("button");
      retryBtn.type = "button";
      retryBtn.className =
        "mt-4 inline-flex items-center justify-center rounded-md bg-destructive px-4 py-2 text-sm font-medium text-destructive-foreground hover:bg-destructive/90";
      retryBtn.textContent = "Retry File Selection";
      retryBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        state.error = false;
        render();
        fileInput.click();
      });

      wrap.append(iconWrap, title, sub, retryBtn);
      content.appendChild(wrap);
      return;
    }

    if (state.objectUrl) {
      const wrap = document.createElement("div");
      wrap.className = "relative group w-full h-full flex items-center justify-center";

      const img = document.createElement("img");
      img.src = state.objectUrl;
      img.alt = "Uploaded File";
      img.className = "max-h-full max-w-full object-contain p-2 rounded-md";

      const removeBtn = document.createElement("button");
      removeBtn.type = "button";
      removeBtn.disabled = state.isDeleting;
      removeBtn.title = "Remove file";
      removeBtn.className =
        "absolute top-2 right-2 inline-flex size-8 items-center justify-center rounded-md bg-destructive text-destructive-foreground shadow-sm hover:bg-destructive/90 disabled:opacity-50";
      removeBtn.innerHTML = state.isDeleting
        ? '<svg xmlns="http://www.w3.org/2000/svg" class="size-4 animate-spin" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M21 12a9 9 0 1 1-6.219-8.56"/></svg>'
        : '<svg xmlns="http://www.w3.org/2000/svg" class="size-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></svg>';

      removeBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        void handleRemoveFile();
      });

      wrap.append(img, removeBtn);
      content.appendChild(wrap);
      return;
    }

    const emptyWrap = document.createElement("div");
    emptyWrap.className = "text-center cursor-pointer";

    const iconWrap = document.createElement("div");
    iconWrap.className =
      "flex items-center justify-center mx-auto mb-4 rounded-full size-12 bg-muted text-muted-foreground";
    iconWrap.innerHTML =
      '<svg xmlns="http://www.w3.org/2000/svg" class="size-6" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M4 14.899A7 7 0 1 1 15.71 8h1.79a4.5 4.5 0 0 1 2.5 8.242"/><path d="M12 12v9"/><path d="m16 16-4-4-4 4"/></svg>';

    const prompt = document.createElement("p");
    prompt.className = "text-base font-semibold text-foreground";
    prompt.innerHTML =
      'Drop your files here or <span class="font-bold text-primary">click to upload</span>';

    const selectBtn = document.createElement("button");
    selectBtn.type = "button";
    selectBtn.className =
      "mt-4 inline-flex items-center justify-center rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground hover:bg-primary/90";
    selectBtn.textContent = "Select File";
    selectBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      fileInput.click();
    });

    emptyWrap.append(iconWrap, prompt, selectBtn);
    content.appendChild(emptyWrap);
  }

  async function uploadFile(file: File): Promise<void> {
    if (!ALLOWED_IMAGE_TYPES.has(file.type)) {
      toast("Invalid file type. Only JPG, PNG, WEBP, and GIF are allowed.", "error");
      return;
    }

    if (file.size < 1 || file.size > MAX_FILE_SIZE) {
      toast("File size exceeds the 5 MB limit.", "error");
      return;
    }

    revokeLocalObjectUrl();
    state.uploading = true;
    state.progress = 0;
    state.error = false;
    state.fileName = file.name;
    state.objectUrl = URL.createObjectURL(file);
    render();

    try {
      const presignedResponse = await fetch("/api/s3/upload", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          fileName: file.name,
          contentType: file.type,
          size: file.size,
          isImage: true,
        }),
      });

      if (!presignedResponse.ok) {
        const errorData = (await presignedResponse.json().catch(() => ({}))) as {
          error?: string;
        };
        toast(errorData.error || "Failed to get presigned URL", "error");
        revokeLocalObjectUrl();
        state.uploading = false;
        state.progress = 0;
        state.error = true;
        state.objectUrl = null;
        render();
        return;
      }

      const { presignedUrl, key } = (await presignedResponse.json()) as {
        presignedUrl: string;
        key: string;
      };

      await new Promise<void>((resolve, reject) => {
        const xhr = new XMLHttpRequest();
        xhr.upload.onprogress = (event) => {
          if (event.lengthComputable) {
            state.progress = Math.round((event.loaded / event.total) * 100);
            render();
          }
        };
        xhr.onload = () => {
          if (xhr.status === 200 || xhr.status === 204) {
            state.progress = 100;
            state.uploading = false;
            state.key = key;
            syncTargetInput(targetInput, key);
            toast("File Uploaded Successfully", "success");
            render();
            resolve();
          } else {
            reject(new Error("Upload failed"));
          }
        };
        xhr.onerror = () => reject(new Error("Upload failed"));

        xhr.open("PUT", presignedUrl);
        xhr.setRequestHeader("Content-Type", file.type);
        xhr.send(file);
      });
    } catch {
      toast("Something went wrong during upload", "error");
      revokeLocalObjectUrl();
      state.uploading = false;
      state.progress = 0;
      state.error = true;
      state.objectUrl = null;
      render();
    }
  }

  async function handleRemoveFile(): Promise<void> {
    if (state.isDeleting || !state.key) return;

    state.isDeleting = true;
    render();

    try {
      const response = await fetch("/api/s3/delete", {
        method: "DELETE",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ key: state.key }),
      });

      if (!response.ok) {
        toast("Failed to remove file from storage", "error");
        state.isDeleting = false;
        state.error = true;
        render();
        return;
      }

      revokeLocalObjectUrl();
      state.key = "";
      state.fileName = "";
      state.objectUrl = null;
      state.isDeleting = false;
      state.error = false;
      syncTargetInput(targetInput, "");
      toast("File removed successfully", "success");
      render();
    } catch {
      toast("Error removing file. Please try again.", "error");
      state.isDeleting = false;
      state.error = true;
      render();
    }
  }

  card.addEventListener("click", () => {
    if (!state.uploading && !state.objectUrl) {
      fileInput.click();
    }
  });

  fileInput.addEventListener("change", () => {
    const file = fileInput.files?.[0];
    fileInput.value = "";
    if (file) {
      void uploadFile(file);
    }
  });

  card.addEventListener("dragover", (e) => {
    e.preventDefault();
    if (state.uploading || state.objectUrl) return;
    if (!isDragActive) {
      isDragActive = true;
      updateCardClass();
    }
  });

  card.addEventListener("dragleave", (e) => {
    e.preventDefault();
    if (isDragActive) {
      isDragActive = false;
      updateCardClass();
    }
  });

  card.addEventListener("drop", (e) => {
    e.preventDefault();
    isDragActive = false;
    updateCardClass();
    if (state.uploading || state.objectUrl) return;

    const files = e.dataTransfer?.files;
    if (files && files.length > 1) {
      toast("Too many files selected, max is 1", "error");
      return;
    }

    const file = files?.[0];
    if (file) {
      void uploadFile(file);
    }
  });

  render();
}

export function initUploaders(scope: ParentNode = document): void {
  scope.querySelectorAll<HTMLElement>("[data-uploader]").forEach((el) => {
    mountUploader(el);
  });
}

document.addEventListener("DOMContentLoaded", () => initUploaders());
document.body.addEventListener("htmx:afterSwap", (evt: Event) => {
  const detail = (evt as CustomEvent<{ elt?: ParentNode }>).detail;
  initUploaders(detail?.elt ?? document);
});
