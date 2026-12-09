import { Editor } from "@tiptap/core";
import StarterKit from "@tiptap/starter-kit";
import TextAlign from "@tiptap/extension-text-align";
import Image from "@tiptap/extension-image";
import Youtube from "@tiptap/extension-youtube";
import {
  TextStyle,
  LineHeight,
  FontSize,
  FontFamily,
} from "@tiptap/extension-text-style";
import { Table, TableRow, TableCell, TableHeader } from "@tiptap/extension-table";
import Compressor from "compressorjs";

const DEFAULT_FONT_FAMILY = "Inter";
const DEFAULT_FONT_SIZE = "16px";
const DEFAULT_LINE_HEIGHT = "1.5";

const FONT_FAMILIES = [
  "Inter",
  "Manrope",
  "Merriweather",
  "Roboto Mono",
  "serif",
  "monospace",
];
const FONT_SIZES = ["12px", "14px", "16px", "18px", "24px", "32px"];
const LINE_HEIGHTS = ["1", "1.15", "1.5", "1.75", "2"];

function toast(message: string, variant: "success" | "error" | "info" = "info"): void {
  if (typeof window.cercToast === "function") {
    window.cercToast(message, variant);
  }
}

function constructS3FileUrl(key: string): string {
  const encodedKey = key.split("/").map(encodeURIComponent).join("/");
  return `/api/s3/file/${encodedKey}`;
}

async function uploadCompressedImage(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    new Compressor(file, {
      quality: 0.6,
      mimeType: "image/webp",
      success(result) {
        const compressed = result as File;
        toast("Uploading image...", "info");

        fetch("/api/s3/upload", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            fileName: file.name || "pasted-image.webp",
            contentType: compressed.type || "image/webp",
            size: compressed.size,
            isImage: true,
          }),
        })
          .then((res) => {
            if (!res.ok) throw new Error("Failed to get presigned URL");
            return res.json() as Promise<{ presignedUrl: string; key: string }>;
          })
          .then(async ({ presignedUrl, key }) => {
            const uploadRes = await fetch(presignedUrl, {
              method: "PUT",
              body: compressed,
              headers: {
                "Content-Type": compressed.type || "image/webp",
              },
            });
            if (!uploadRes.ok) throw new Error("Failed to upload image to storage");
            toast("Image uploaded", "success");
            resolve(constructS3FileUrl(key));
          })
          .catch((err) => {
            toast("Image upload failed", "error");
            reject(err);
          });
      },
      error(err) {
        toast("Image compression failed", "error");
        reject(err);
      },
    });
  });
}

function resolveTargetInput(root: HTMLElement): HTMLInputElement | HTMLTextAreaElement | null {
  const selector = root.dataset.targetInput;
  if (selector) {
    const found = document.querySelector<HTMLInputElement | HTMLTextAreaElement>(selector);
    if (found) return found;
  }
  return root.querySelector<HTMLInputElement | HTMLTextAreaElement>(
    'input[type="hidden"], textarea',
  );
}

function parseInitialContent(raw: string | undefined, isCourse: boolean): unknown {
  const trimmed = raw?.trim();
  if (!trimmed) {
    return isCourse ? "<p>Hello World</p>" : "";
  }
  if (trimmed.startsWith("{") || trimmed.startsWith("[")) {
    try {
      return JSON.parse(trimmed);
    } catch {
      return trimmed;
    }
  }
  return trimmed;
}

function createToolbarButton(
  label: string,
  title: string,
  onClick: () => void,
): HTMLButtonElement {
  const btn = document.createElement("button");
  btn.type = "button";
  btn.title = title;
  btn.setAttribute("aria-label", title);
  btn.textContent = label;
  btn.className =
    "inline-flex h-8 min-w-8 px-2 items-center justify-center rounded-md text-xs font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground disabled:pointer-events-none disabled:opacity-40";
  btn.addEventListener("click", (e) => {
    e.preventDefault();
    onClick();
  });
  return btn;
}

function createToolbarSelect(
  title: string,
  options: string[],
  onChange: (value: string) => void,
): HTMLSelectElement {
  const select = document.createElement("select");
  select.title = title;
  select.setAttribute("aria-label", title);
  select.className =
    "h-8 rounded-md border border-input bg-background px-2 text-xs text-foreground focus:outline-none focus:ring-2 focus:ring-ring";
  for (const opt of options) {
    const o = document.createElement("option");
    o.value = opt;
    o.textContent = opt;
    select.appendChild(o);
  }
  select.addEventListener("change", () => onChange(select.value));
  return select;
}

function createDivider(): HTMLDivElement {
  const div = document.createElement("div");
  div.className = "w-px h-6 bg-border mx-1";
  return div;
}

function mountTiptapEditor(root: HTMLElement): void {
  if (root.dataset.tiptapMounted === "true") return;
  root.dataset.tiptapMounted = "true";

  const mode = root.dataset.tiptapEditor === "lesson" ? "lesson" : "course";
  const isLesson = mode === "lesson";
  const targetInput = resolveTargetInput(root);
  const initialContent = parseInitialContent(targetInput?.value, !isLesson);

  const wrapper = document.createElement("div");
  wrapper.className = "w-full border border-input rounded-lg bg-background dark:bg-input/30";

  const toolbar = document.createElement("div");
  toolbar.className =
    "border-b border-input rounded-t-lg p-2 bg-card flex flex-wrap gap-1 items-center sticky top-0 z-30";

  const editorMount = document.createElement("div");

  wrapper.append(toolbar, editorMount);
  root.appendChild(wrapper);

  const extensions = [
    StarterKit,
    TextStyle,
    LineHeight.configure({ types: ["textStyle"] }),
    FontSize.configure({ types: ["textStyle"] }),
    FontFamily.configure({ types: ["textStyle"] }),
    TextAlign.configure({
      types: isLesson ? ["heading", "paragraph", "image"] : ["heading", "paragraph"],
    }),
    Table.configure({ resizable: true }),
    TableRow,
    TableCell,
    TableHeader,
  ];

  if (isLesson) {
    extensions.push(
      Image.configure({
        inline: true,
        allowBase64: false,
        HTMLAttributes: {
          class: "rounded-lg border shadow-sm max-w-full h-auto my-4",
        },
      }),
      Youtube.configure({
        controls: false,
        nocookie: true,
        HTMLAttributes: {
          class: "w-full aspect-video rounded-lg shadow-sm border",
        },
      }),
    );
  }

  const editor = new Editor({
    element: editorMount,
    extensions,
    content: initialContent as string,
    editorProps: {
      attributes: {
        class:
          "min-h-[300px] p-4 focus:outline-none prose prose-sm sm:prose lg:prose-lg xl:prose-xl dark:prose-invert !w-full !max-w-none",
      },
      ...(isLesson
        ? {
            handlePaste: (view, event) => {
              const items = Array.from(event.clipboardData?.items || []);
              const imageItem = items.find((item) => item.type.startsWith("image/"));
              if (!imageItem) return false;

              event.preventDefault();
              const file = imageItem.getAsFile();
              if (file) {
                void uploadCompressedImage(file).then((url) => {
                  const imageNode = view.state.schema.nodes.image;
                  if (imageNode) {
                    const node = imageNode.create({ src: url });
                    view.dispatch(view.state.tr.replaceSelectionWith(node));
                  }
                });
              }
              return true;
            },
            handleDrop: (view, event, _slice, moved) => {
              if (moved || !event.dataTransfer?.files?.[0]) return false;
              const file = event.dataTransfer.files[0];
              if (!file.type.startsWith("image/")) return false;

              event.preventDefault();
              void uploadCompressedImage(file).then((url) => {
                const coords = view.posAtCoords({
                  left: event.clientX,
                  top: event.clientY,
                });
                const imageNode = view.state.schema.nodes.image;
                if (coords && imageNode) {
                  const node = imageNode.create({ src: url });
                  view.dispatch(view.state.tr.insert(coords.pos, node));
                }
              });
              return true;
            },
          }
        : {}),
    },
    onCreate: ({ editor: ed }) => {
      ed.chain()
        .setFontFamily(DEFAULT_FONT_FAMILY)
        .setFontSize(DEFAULT_FONT_SIZE)
        .setLineHeight(DEFAULT_LINE_HEIGHT)
        .run();
    },
    onUpdate: ({ editor: ed }) => {
      if (targetInput) {
        targetInput.value = JSON.stringify(ed.getJSON());
        targetInput.dispatchEvent(new Event("input", { bubbles: true }));
        targetInput.dispatchEvent(new Event("change", { bubbles: true }));
      }
    },
  });

  // --- Build Toolbar Controls ---
  const btnBold = createToolbarButton("B", "Bold", () =>
    editor.chain().focus().toggleBold().run(),
  );
  btnBold.classList.add("font-bold");

  const btnItalic = createToolbarButton("I", "Italic", () =>
    editor.chain().focus().toggleItalic().run(),
  );
  btnItalic.classList.add("italic");

  const btnStrike = createToolbarButton("S", "Strikethrough", () =>
    editor.chain().focus().toggleStrike().run(),
  );
  btnStrike.classList.add("line-through");

  const btnH1 = createToolbarButton("H1", "Heading 1", () =>
    editor.chain().focus().toggleHeading({ level: 1 }).run(),
  );
  const btnH2 = createToolbarButton("H2", "Heading 2", () =>
    editor.chain().focus().toggleHeading({ level: 2 }).run(),
  );
  const btnH3 = createToolbarButton("H3", "Heading 3", () =>
    editor.chain().focus().toggleHeading({ level: 3 }).run(),
  );
  const btnBullet = createToolbarButton("• List", "Bullet List", () =>
    editor.chain().focus().toggleBulletList().run(),
  );
  const btnOrdered = createToolbarButton("1. List", "Ordered List", () =>
    editor.chain().focus().toggleOrderedList().run(),
  );

  toolbar.append(
    btnBold,
    btnItalic,
    btnStrike,
    btnH1,
    btnH2,
    btnH3,
    btnBullet,
    btnOrdered,
    createDivider(),
  );

  let btnYoutube: HTMLButtonElement | null = null;
  let btnImage: HTMLButtonElement | null = null;

  if (isLesson) {
    btnYoutube = createToolbarButton("YT", "Embed YouTube Video", () => {
      const url = window.prompt("Enter YouTube Video URL (https://www.youtube.com/watch?v=...):");
      if (url && url.trim()) {
        editor.commands.setYoutubeVideo({ src: url.trim() });
      }
    });

    const imageInput = document.createElement("input");
    imageInput.type = "file";
    imageInput.accept = "image/*";
    imageInput.className = "hidden";
    imageInput.addEventListener("change", () => {
      const file = imageInput.files?.[0];
      imageInput.value = "";
      if (file) {
        void uploadCompressedImage(file).then((url) => {
          editor.chain().focus().setImage({ src: url }).run();
        });
      }
    });

    btnImage = createToolbarButton("Img", "Upload Image", () => imageInput.click());
    toolbar.append(btnYoutube, btnImage, imageInput, createDivider());
  }

  const btnAlignLeft = createToolbarButton("Left", "Align Left", () =>
    editor.chain().focus().setTextAlign("left").run(),
  );
  const btnAlignCenter = createToolbarButton("Center", "Align Center", () =>
    editor.chain().focus().setTextAlign("center").run(),
  );
  const btnAlignRight = createToolbarButton("Right", "Align Right", () =>
    editor.chain().focus().setTextAlign("right").run(),
  );

  toolbar.append(btnAlignLeft, btnAlignCenter, btnAlignRight, createDivider());

  const fontSelect = createToolbarSelect("Font Family", FONT_FAMILIES, (v) =>
    editor.chain().focus().setFontFamily(v).run(),
  );
  const sizeSelect = createToolbarSelect("Font Size", FONT_SIZES, (v) =>
    editor.chain().focus().setFontSize(v).run(),
  );
  const lineHeightSelect = createToolbarSelect("Line Height", LINE_HEIGHTS, (v) =>
    editor.chain().focus().setLineHeight(v).run(),
  );

  toolbar.append(fontSelect, sizeSelect, lineHeightSelect, createDivider());

  // Table Controls
  const btnInsertTable = createToolbarButton("Table", "Insert 3x3 Table", () =>
    editor.chain().focus().insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run(),
  );
  const tableContextualWrap = document.createElement("div");
  tableContextualWrap.className = "hidden sm:flex items-center gap-1";

  const btnRowBefore = createToolbarButton("+Row↑", "Add Row Before", () =>
    editor.chain().focus().addRowBefore().run(),
  );
  const btnRowAfter = createToolbarButton("+Row↓", "Add Row After", () =>
    editor.chain().focus().addRowAfter().run(),
  );
  const btnColBefore = createToolbarButton("+Col←", "Add Column Before", () =>
    editor.chain().focus().addColumnBefore().run(),
  );
  const btnColAfter = createToolbarButton("+Col→", "Add Column After", () =>
    editor.chain().focus().addColumnAfter().run(),
  );
  const btnDelRow = createToolbarButton("-Row", "Delete Row", () =>
    editor.chain().focus().deleteRow().run(),
  );
  btnDelRow.classList.add("text-destructive");
  const btnDelCol = createToolbarButton("-Col", "Delete Column", () =>
    editor.chain().focus().deleteColumn().run(),
  );
  btnDelCol.classList.add("text-destructive");
  const btnMerge = createToolbarButton("Merge", "Merge Cells", () =>
    editor.chain().focus().mergeCells().run(),
  );
  const btnSplit = createToolbarButton("Split", "Split Cell", () =>
    editor.chain().focus().splitCell().run(),
  );
  const btnHeader = createToolbarButton("Hdr", "Toggle Header Row", () =>
    editor.chain().focus().toggleHeaderRow().run(),
  );
  const btnDelTable = createToolbarButton("DelTbl", "Delete Table", () =>
    editor.chain().focus().deleteTable().run(),
  );
  btnDelTable.classList.add("text-destructive");

  tableContextualWrap.append(
    btnRowBefore,
    btnRowAfter,
    btnColBefore,
    btnColAfter,
    btnDelRow,
    btnDelCol,
    btnMerge,
    btnSplit,
    btnHeader,
    btnDelTable,
  );

  toolbar.append(btnInsertTable, tableContextualWrap, createDivider());

  const btnUndo = createToolbarButton("Undo", "Undo", () =>
    editor.chain().focus().undo().run(),
  );
  const btnRedo = createToolbarButton("Redo", "Redo", () =>
    editor.chain().focus().redo().run(),
  );
  toolbar.append(btnUndo, btnRedo);

  function setActiveState(btn: HTMLButtonElement, active: boolean): void {
    btn.classList.toggle("bg-muted", active);
    btn.classList.toggle("text-foreground", active);
  }

  function syncToolbarState(): void {
    setActiveState(btnBold, editor.isActive("bold"));
    setActiveState(btnItalic, editor.isActive("italic"));
    setActiveState(btnStrike, editor.isActive("strike"));
    setActiveState(btnH1, editor.isActive("heading", { level: 1 }));
    setActiveState(btnH2, editor.isActive("heading", { level: 2 }));
    setActiveState(btnH3, editor.isActive("heading", { level: 3 }));
    setActiveState(btnBullet, editor.isActive("bulletList"));
    setActiveState(btnOrdered, editor.isActive("orderedList"));
    setActiveState(btnAlignLeft, editor.isActive({ textAlign: "left" }));
    setActiveState(btnAlignCenter, editor.isActive({ textAlign: "center" }));
    setActiveState(btnAlignRight, editor.isActive({ textAlign: "right" }));

    if (btnYoutube) setActiveState(btnYoutube, editor.isActive("youtube"));
    if (btnImage) setActiveState(btnImage, editor.isActive("image"));

    const attrs = editor.getAttributes("textStyle") ?? {};
    fontSelect.value = (attrs.fontFamily as string) || DEFAULT_FONT_FAMILY;
    sizeSelect.value = (attrs.fontSize as string) || DEFAULT_FONT_SIZE;
    lineHeightSelect.value = (attrs.lineHeight as string) || DEFAULT_LINE_HEIGHT;

    const inTable = editor.isActive("table");
    setActiveState(btnInsertTable, inTable);
    tableContextualWrap.classList.toggle("hidden", !inTable);
    if (inTable) {
      btnRowBefore.disabled = !editor.can().addRowBefore();
      btnRowAfter.disabled = !editor.can().addRowAfter();
      btnColBefore.disabled = !editor.can().addColumnBefore();
      btnColAfter.disabled = !editor.can().addColumnAfter();
      btnDelRow.disabled = !editor.can().deleteRow();
      btnDelCol.disabled = !editor.can().deleteColumn();
      btnMerge.disabled = !editor.can().mergeCells();
      btnSplit.disabled = !editor.can().splitCell();
      btnHeader.disabled = !editor.can().toggleHeaderRow();
      setActiveState(btnHeader, editor.isActive("tableHeader"));
      btnDelTable.disabled = !editor.can().deleteTable();
    }

    btnUndo.disabled = !editor.can().undo();
    btnRedo.disabled = !editor.can().redo();
  }

  editor.on("selectionUpdate", syncToolbarState);
  editor.on("transaction", syncToolbarState);
  syncToolbarState();
}

export function initTiptapEditors(scope: ParentNode = document): void {
  scope.querySelectorAll<HTMLElement>("[data-tiptap-editor]").forEach((el) => {
    mountTiptapEditor(el);
  });
}

document.addEventListener("DOMContentLoaded", () => initTiptapEditors());
document.body.addEventListener("htmx:afterSwap", (evt: Event) => {
  const detail = (evt as CustomEvent<{ elt?: ParentNode }>).detail;
  initTiptapEditors(detail?.elt ?? document);
});
