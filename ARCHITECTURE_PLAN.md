# CERC LMS — Rust Migration Architecture Blueprint (Phase 1)

> **Status:** Phase 1 Blueprint (No application Rust code implemented yet).  
> **Source Codebase Audited:** `c:\Users\lonovo\code\CERC\cerc-lms` (Next.js `16.2.6`, React `19.2.6`, Prisma `7.1.0`, PostgreSQL, `better-auth` `1.3.27`, Tailwind CSS v4, TipTap v3, `@aws-sdk/client-s3`, `@arcjet/next`).  
> **Target Output Directory:** `C:\Users\lonovo\code\cerc-lms-rust-rewrite`

---

## 1. Recommended Architecture

### Primary Stack: **Axum (SSR) + Askama + HTMX + Tailwind CSS v4 + Minimal Vite ESM Islands**

CERC LMS is predominantly a multi-role, form-and-table workflow platform (authentication/verification gating, curriculum roadmaps, course catalog/enrollment, sequential lesson viewer, submission grading, leaderboards, and admin management). Only **four** UI surfaces genuinely require stateful client-side JavaScript:
1. **TipTap v3 Rich-Text Editor** (`CourseEditor.tsx`, `LessonEditor.tsx`) with table editing, font styling, YouTube embeds, and clipboard/drag-and-drop WebP image compression + S3 upload.
2. **Drag-and-Drop Reordering** (`CourseStructure.tsx` chapters/lessons and `CurriculumDesignBuilder.tsx` two-panel course pool/canvas).
3. **30-Day Enrollment Bar Chart** (`ChartAreaInteractive.tsx` via Recharts).
4. **File Upload Progress & Micro-UX** (`Uploader.tsx` XHR presigned `PUT` progress, `canvas-confetti`, dark-mode toggle, and Zen mode sidebar toggle).

#### Why Axum + Askama + HTMX + Thin Vite Islands is the Best Fit
* **Eliminates double-rendering & auth waterfalls:** Next.js currently runs `proxy.ts` (self-fetching `/api/auth/get-session` over HTTP), then re-runs `requireSession()` / `auth.api.getSession()` in layouts, pages, and data helpers, and finally runs `authClient.useSession()` on the client. An Axum SSR architecture resolves auth/session **once per HTTP request** in middleware/extractors and injects user context directly into compiled templates.
* **Compile-time safe HTML templates + zero SPA state duplication:** `Askama` verifies template fields and types at `cargo build` time. `HTMX` handles search debouncing, pagination, filter selects, status/role modal submissions, division leaderboard tabs, and lesson completion without maintaining a duplicate TypeScript client router, API DTO layer, or React state store.
* **Native Rust Rich-Text Rendering & Markdown Export:** `Course.description` and `Lesson.description` are stored in PostgreSQL as serialized TipTap ProseMirror JSON (`{"type":"doc","content":[...]}`). By writing a dedicated `cerc-richtext` crate using `serde_json` + `ammonia`, all read-only course/lesson views (`CourseContent`, `AdminLessonContent`, `RichTextRenderer`) render **zero-JS server-side HTML**, and `exportCourseToMarkdown` runs natively in Rust with zero Node.js dependency.
* **Preserves visual styling & existing browser capabilities:** Tailwind CSS v4 tokens in `app/globals.css` (`--background`, `--primary`, `.dark`, `@tailwindcss/typography`) compile cleanly via `@tailwindcss/cli` / Vite CSS, while a tiny Vite bundle (`<script type="module">`) mounts TipTap v3 (editing only), SortableJS (drag-and-drop), Chart.js (dashboard bar chart), and S3 XHR uploaders via `data-*` attributes.

#### Alternatives Considered & Rejected
| Option | Trade-off | Verdict |
|---|---|---|
| **Leptos / Dioxus (Full-stack Rust WASM)** | No native Rust equivalent to TipTap v3 + ProseMirror table/font/resize plugins; would still require JS FFI wrappers while adding WASM bundle weight, hydration complexity, and slower UI iteration. | Rejected |
| **Axum JSON API + Thin React/Vite SPA** | Preserves existing shadcn/TipTap JSX, but keeps dual-language schema validation (Rust + Zod), client-side routing/auth loading states, and forces maintaining two separate build/runtime stacks. (Viable fallback only if 100% React component reuse is prioritized over a Rust-native web stack.) | Rejected as primary |

---

## 2. Crate Stack & Cargo Workspace Layout

Use a **4-crate Cargo Workspace** so pure domain invariants, TipTap AST conversion, PostgreSQL queries, and Axum HTTP/UI delivery compile cleanly in parallel and can be tested independently.

### Exact Crate Choices

| Concern | Crate(s) | Notes & Rationale |
|---|---|---|
| **Async Runtime** | `tokio` (`full`) | Standard async runtime for Axum and SQLx. |
| **HTTP Server & Middleware** | `axum` (`0.8`, `macros`), `tower`, `tower-http` (`trace`, `compression-gzip`, `fs`, `limit`, `set-header`, `cors`, `request-id`) | Ergonomic typed extractors (`FromRequestParts`), clean router nesting for `/dashboard`, `/admin`, `/api/*`, and static file serving. |
| **Templates / SSR UI** | `askama` (`0.13+`), `serde_json` | Compile-time checked Jinja2-like templates. Wrap `T: askama::Template` in a small `HtmlTemplate<T>(pub T)` `IntoResponse` helper rather than `askama_axum` to avoid Axum 0.7/0.8 version conflicts. |
| **Database & Migrations** | `sqlx` (`0.8`, `postgres`, `runtime-tokio`, `chrono`, `uuid`, `macros`, `migrate`) | Compile-time checked SQL against existing PostgreSQL schema; explicit SQL fixes Prisma query bugs (OR overwrite, race conditions, window-function rankings). |
| **Validation & Serialization** | `serde` (`derive`), `serde_json`, `validator` (`derive`), `slug` / custom slugifier | Replaces `zod` schemas and `slugify`. |
| **Auth, Crypto & Cookies** | `axum-extra` (`cookie` with `SignedCookieJar` / `PrivateCookieJar`), `scrypt`, `argon2`, `hmac`, `sha2`, `hex`, `base64`, `subtle`, `rand` | `scrypt` verifies legacy `better-auth` (`salt:key`) hashes; `argon2` hashes new registrations & lazy upgrades; `hmac`+`sha2` verifies/signs session cookies. |
| **Rate Limiting & Bot/Email Guard** | `governor` / `tower_governor`, `mail-parser` or email regex + disposable domain blocklist (`hickory-resolver` optional MX check) | Replaces `@arcjet/next` rate-limiting (`fixedWindow` / `slidingWindow`), signup email validation, and bot UA filtering without external SaaS lock-in. |
| **S3 Storage (Tigris / S3-compatible)** | `aws-config`, `aws-sdk-s3` (`presigning`) | Replaces `@aws-sdk/client-s3` + `@aws-sdk/s3-request-presigner`; supports `AWS_ENDPOINT_URL_S3` and presigned `PutObject` / `GetObject` / `DeleteObject`. |
| **Rich Text & Sanitization** | `ammonia`, `html-escape` | Safe HTML output when converting TipTap ProseMirror JSON -> HTML in `cerc-richtext`. |
| **Caching** | `moka` (`future`) | Replaces `next/cache` (`unstable_cache` + `revalidateTag`) with explicit TTL caches (`leaderboard`: 30s, `admin-stats`: 60s) and `.invalidate_all()` on mutations. |
| **Errors & Observability** | `thiserror`, `anyhow` (startup/CLI only), `tracing`, `tracing-subscriber` (`env-filter`, `json`), `uuid`, `chrono` | Structured error mapping (`AppError` -> HTTP status + HTML/HTMX/JSON response) and JSON/pretty request logs. |
| **Config / Env** | `dotenvy`, `serde` + `envy` (or explicit `Config::from_env()` struct) | Startup-fails on missing required env vars (replacing `@t3-oss/env-nextjs`). |

### Directory Tree

```text
cerc-lms-rust-rewrite/
├── Cargo.toml                         # Workspace root ([workspace] members = ["crates/*"])
├── ARCHITECTURE_PLAN.md               # This blueprint
├── .env.example                       # Documented env contract
├── package.json                       # Build-time ONLY: Tailwind CSS v4 CLI + Vite ESM islands
├── vite.config.ts                     # Bundles frontend/src/* -> static/assets/
├── frontend/
│   ├── css/
│   │   └── app.css                    # Ported from app/globals.css (Tailwind v4 + typography)
│   └── src/
│       ├── main.ts                    # Alpine/HTMX boot, theme toggle, zen mode, confetti trigger
│       ├── tiptap-editor.ts           # TipTap v3 CourseEditor & LessonEditor + WebP compressor
│       ├── dnd.ts                     # SortableJS for CourseStructure & CurriculumDesignBuilder
│       ├── uploader.ts                # S3 presigned PUT uploader with progress & delete
│       └── charts.ts                  # Chart.js 30-day enrollment bar chart
├── static/                            # Served via ServeDir("/static") & root icons
│   ├── assets/                        # Vite/Tailwind build outputs (app.css, main.js, tiptap.js)
│   ├── Logo-CERC-presspadding.webp
│   ├── opengraph-image.png
│   ├── favicon.ico
│   ├── apple-icon.png
│   ├── icon0.svg
│   ├── icon1.png
│   ├── web-app-manifest-192x192.png
│   ├── web-app-manifest-512x512.png
│   └── manifest.json
├── migrations/                        # Baseline copy of Prisma SQL + future sqlx migrations
│   └── 20261114154104_init.sql
└── crates/
    ├── cerc-domain/
    │   ├── Cargo.toml
    │   └── src/
    │       ├── lib.rs
    │       ├── enums.rs               # Role, Division, UserStatus, CourseStatus, etc. + ROLE_LEVELS
    │       ├── rbac.rs                # check_role, check_division_access, can_manage_course
    │       ├── models.rs              # Pure domain structs & view projections
    │       ├── validation.rs          # Input DTOs & validator rules (course, chapter, lesson, etc.)
    │       └── error.rs               # DomainError (thiserror)
    ├── cerc-richtext/
    │   ├── Cargo.toml
    │   └── src/
    │       ├── lib.rs
    │       ├── ast.rs                 # Serde structs for TipTap ProseMirror JSON nodes & marks
    │       ├── html.rs                # ProseMirror JSON -> ammonia-sanitized HTML (SSR viewer)
    │       └── markdown.rs            # ProseMirror JSON + Course tree -> Markdown export
    ├── cerc-db/
    │   ├── Cargo.toml
    │   └── src/
    │       ├── lib.rs                 # PgPool initialization, health check & module declarations
    │       ├── types.rs                 # sqlx::Type enum mappings matching quoted Postgres enums
    │       ├── audit.rs                 # Shared append-only insert_admin_log helper (used across slices)
    │       ├── auth_repo.rs             # Single-query session+user+curriculum lookup, user/account/onboarding
    │       ├── course_repo.rs           # Admin course, chapter, lesson CRUD & ordering transactions
    │       ├── curriculum_repo.rs       # Learner curriculum timeline & prerequisite read queries
    │       ├── curriculum_admin_repo.rs # Admin curriculum CRUD, archive & design structure swap
    │       ├── enrollment_repo.rs       # Learner dashboard stats, enrollments, progress & lesson viewer
    │       ├── submission_repo.rs       # Submissions, links, atomic grading + point increment
    │       ├── leaderboard_repo.rs      # Global (top 20) & division (top 15) + SQL ROW_NUMBER() queries
    │       └── admin_repo.rs            # Admin overview stats, 30d enrollments, users filter & logs queries
    └── cerc-web/
        ├── Cargo.toml
        ├── build.rs                   # Optional Askama/asset checks
        ├── templates/                 # Askama HTML templates + HTMX partials
        │   ├── layouts/
        │   │   ├── base.html          # <head>, fonts, theme script, sonner/toast container
        │   │   ├── auth.html          # Centered auth shell
        │   │   ├── pending.html       # Onboarding shell
        │   │   ├── app_shell.html     # Shared Sidebar + Header (user + admin nav variants)
        │   │   └── learn_shell.html   # Zen-mode split sidebar + lesson pane (learner & preview)
        │   ├── auth/                  # login.html, register.html
        │   ├── pending/               # waiting_approval.html, rejected.html, select_curriculum.html
        │   ├── dashboard/             # index.html, curriculum.html, leaderboard.html, submission.html
        │   ├── courses/               # detail.html, learn.html
        │   ├── admin/                 # index.html, users.html, review.html, logs.html, leaderboard.html
        │   │   ├── courses/           # list.html, create.html, edit.html, delete.html, lesson_edit.html, preview.html, preview_learn.html
        │   │   └── curriculum/        # list.html, design.html
        │   └── partials/              # HTMX fragments (tables, modals, progress cards, toast OOB)
        └── src/
            ├── main.rs                # Tokio main, tracing, config, state, graceful shutdown
            ├── config.rs              # Env config loader & validator
            ├── state.rs               # AppState (PgPool, S3Client, Cache, RateLimiters, Config)
            ├── error.rs               # AppError (thiserror) -> HTML/HTMX/JSON IntoResponse
            ├── middleware/
            │   ├── mod.rs
            │   ├── auth.rs            # Single-lookup AuthSessionLayer + typed Axum extractors
            │   └── rate_limit.rs      # Governor rate limiters + email/bot checks
            ├── services/
            │   ├── password.rs        # scrypt (better-auth compat) + argon2id + lazy upgrade
            │   ├── cookie.rs          # HMAC-SHA256 session cookie signing/verification
            │   └── s3.rs              # Presigned PUT, GetObject stream, DeleteObject
            └── routes/
                ├── mod.rs             # Router composition & fallback (404)
                ├── auth.rs            # GET/POST /login, /register, POST /logout, /api/auth/* compat
                ├── pending.rs         # /waiting-approval, /rejected, /select-curriculum
                ├── dashboard.rs       # / -> /dashboard, /dashboard, /dashboard/curriculum
                ├── courses.rs         # /dashboard/courses/:slug, enroll, learn/:lessonId, complete
                ├── submissions.rs     # /dashboard/submission + create
                ├── leaderboard.rs     # /dashboard/leaderboard, /dashboard/leaderboard/division
                ├── s3.rs              # /api/s3/upload, /api/s3/file/*key, /api/s3/delete
                └── admin/
                    ├── mod.rs
                    ├── overview.rs    # /admin
                    ├── courses.rs     # /admin/courses/** (CRUD, structure reorder, lesson, preview, export)
                    ├── curriculum.rs  # /admin/curriculum/** (list, create, archive, design)
                    ├── users.rs       # /admin/users (list, filter, status, role, delete)
                    ├── review.rs      # /admin/review (list, filter, grade)
                    ├── leaderboard.rs # /admin/leaderboard/**
                    └── logs.rs        # /admin/logs
```

### Auth, Sessions & Consolidated Request Extractor Design

### Why Next.js Auth Was Redundant
In the existing app:
1. `proxy.ts` intercepts requests and executes `fetch("${nextUrl.origin}/api/auth/get-session")` over HTTP on every matched path.
2. Layouts (`app/dashboard/layout.tsx`, `app/admin/layout.tsx`, `app/admin/courses/[courseId]/delete/layout.tsx`, `app/admin/courses/[courseId]/preview/learn/[lessonId]/layout.tsx`) call `requireSession()`, performing a second `auth.api.getSession()` DB lookup.
3. `DashboardLayout` performs another `prisma.curriculum.findUnique` check on `selectedCurriculumId`.
4. `SelectCurriculumPage`, `AdminCoursePreviewPage`, `EditRoute`, `DashboardHeader`, `EnrolledCoursesSection`, `RecentActivity`, `SectionCards`, and several data helpers call `requireSession()` or `auth.api.getSession()` again (though RSC `React.cache` deduplicates within one RSC pass, it does not share state with `proxy.ts`, Server Actions, or Client Components).
5. Client components (`DashboardAppSidebar.tsx`, `NavUser.tsx`, `UserTable.tsx`, `UserActions.tsx`) call `authClient.useSession()`, firing an extra browser `GET /api/auth/get-session` request.

### Consolidated Rust Solution: Single-Lookup `AuthContext` + Typed Role/Onboarding Extractors
1. **Middleware (`auth_context_layer`):** Runs once per request on non-static routes.
   - Extracts session cookie (`cerc_session` or legacy `better-auth.session_token`), verifies HMAC-SHA256 signature against `BETTER_AUTH_SECRET` using constant-time comparison (`subtle::ConstantTimeEq`).
   - Executes **one** SQL query joining `"session"`, `"user"`, and `"Curriculum"`:
     ```sql
     SELECT u.id, u.name, u.email, u."emailVerified", u.image, u.role, u.division,
            u.status, u.nim, u.generation, u.banned, u."banReason", u."banExpires",
            u."selectedCurriculumId", u."curriculumStatus", u."totalPoints",
            c.status AS "selectedCurriculumStatus"
     FROM "session" s
     JOIN "user" u ON s."userId" = u.id
     LEFT JOIN "Curriculum" c ON u."selectedCurriculumId" = c.id
     WHERE s.token = $1 AND s."expiresAt" > NOW()
     ```
   - Stores `Option<AuthUser>` in `req.extensions_mut()`, guaranteeing zero duplicate DB session queries across nested handlers or layout templates.
2. **Typed Axum Extractors (`FromRequestParts`):**
   - `OptionalUser(pub Option<AuthUser>)` — used on `/login`, `/register`, `/api/s3/file/*`.
   - `AuthenticatedUser(pub AuthUser)` — redirects unauthenticated HTML requests to `/login?callbackURL=...` (`HX-Redirect` for HTMX, `401` JSON for `/api/*`).
   - `PendingGateUser(pub AuthUser)` — for `/waiting-approval`, `/rejected`, `/logout`.
   - `VerifiedUser(pub AuthUser)` — centralizes the `proxy.ts` + `require-session.ts` + `DashboardLayout` state machine:
     * If `banned == Some(true)` (and `banExpires` is `None` or in future) OR `status IN (Rejected, Archived)` -> redirect `/rejected`.
     * If `status != Verified` OR `role == Guest` -> redirect `/waiting-approval`.
     * If `role` is neither `Admin` nor `Mentor`, AND (`selectedCurriculumId.is_none()` OR `selectedCurriculumStatus != Some(CurriculumStatus::Active)`) -> redirect `/select-curriculum` (unless already on `/select-curriculum`).
   - `MentorUser(pub AuthUser)` — wraps `VerifiedUser` + enforces `role_level(user.role) >= ROLE_LEVELS["MENTOR"]` (else redirects `/not-admin` or `/dashboard`, or returns `403` on API/HTMX mutations).
   - `AdminUser(pub AuthUser)` — wraps `VerifiedUser` + enforces `user.role == Role::Admin`.
3. **Zero client session fetch:** Layouts pass `AuthUser` directly into `app_shell.html` / `user_table.html` templates, removing `authClient.useSession()` entirely.

---

## 3. Complete File & Route Mapping Table

### A. Middleware, Auth, Onboarding & Root App Files

| Current Next.js File | Route / Purpose | Target Rust Module / Asset | Notes |
|---|---|---|---|
| `proxy.ts` | Global bot check, `/` redirect, auth/status/curriculum/admin gating | `cerc-web::middleware::auth` + `rate_limit` | Replaces HTTP self-fetch & `/api/uploadthing` remnant; consolidated into `AuthContext` + extractors. |
| `app/layout.tsx`, `app/globals.css`, `app/manifest.json` | Root HTML, fonts (`DM Sans`, `Lora`, `IBM Plex Mono`), theme provider, toaster, manifest | `templates/layouts/base.html`, `frontend/css/app.css`, `static/manifest.json` | Load Google Fonts or self-host WOFF2; inline theme script prevents FOUC. |
| `app/error.tsx`, `app/not-found.tsx`, `app/not-admin/page.tsx` | Error boundary, 404 page, access restricted page | `cerc-web::error::AppError`, `routes::fallback_404`, `routes::not_admin` + Askama templates | Maps `AppError` cleanly to HTML error page or HTMX toast/JSON. |
| `app/api/auth/[...all]/route.ts`, `lib/auth.ts`, `lib/auth-client.ts` | `better-auth` handler + Arcjet signup/bot/rate-limit + `nim` unique hook | `routes::auth` (`GET/POST /login`, `GET/POST /register`, `POST /logout`) + `services::{password,cookie}` | Drops unused `better-auth` catch-all; preserves `scrypt` password verify & `nim` trim/uniqueness check. |
| `app/(auth)/layout.tsx`, `login/page.tsx`, `login/_components/LoginForm.tsx` | Centered auth layout & email/password login | `templates/layouts/auth.html`, `routes::auth::login_page`, `login_submit` | Redirects authenticated users to `/`. |
| `app/(auth)/register/page.tsx`, `register/_components/SignUpForm.tsx` | Registration (`name`, `email`, `nim`, `generation`, `division`, `password`) | `routes::auth::register_page`, `register_submit` | Creates `"user"` (`GUEST`, `PENDING`) + `"account"` + `"session"` atomically; sets cookie -> `/waiting-approval`. |
| `app/(pending)/layout.tsx`, `waiting-approval/page.tsx`, `_components/LogoutButton.tsx` | Pending approval screen & sign-out | `templates/layouts/pending.html`, `routes::pending::waiting_approval`, `routes::auth::logout` | Uses `PendingGateUser`; verified users auto-redirect to `/dashboard`. |
| `app/(pending)/rejected/page.tsx` | Rejected/banned/archived screen | `routes::pending::rejected` (`templates/pending/rejected.html`) | Uses `PendingGateUser`. |
| `app/(pending)/select-curriculum/page.tsx`, `actions.ts`, `_components/CurriculumSelectionForm.tsx`, `app/data/curriculum/get-curriculum-by-division.ts` | Division curriculum picker & auto-assign if single active curriculum exists | `routes::pending::{select_curriculum_page, select_curriculum_submit}`, `curriculum_repo` | Rate-limited (3/min); verifies `VERIFIED`, no active selected curriculum, matching `division`. |

### B. Learner Dashboard, Courses, Learning, Submissions & Leaderboards

| Current Next.js File | Route / Purpose | Target Rust Module / Asset | Notes |
|---|---|---|---|
| `app/dashboard/layout.tsx`, `app/dashboard/_components/DashboardAppSidebar.tsx` | Learner shell, sidebar nav, `MENTOR`+ redirect -> `/admin`, curriculum status gate | `templates/layouts/app_shell.html`, `VerifiedUser` extractor | Removes dead `navClouds` and `#` `navSecondary` items. |
| `app/dashboard/page.tsx`, `_components/{DashboardHeader,EnrolledCoursesSection,RecentActivity,CourseProgressCard,DashboardSkeletons}.tsx`, `app/data/user/{get-dashboard-stats,get-enrolled-courses,get-recent-submissions}.ts` | Learner dashboard stats (points, completed, active, submissions), enrolled course cards with progress %, recent 5 submissions | `routes::dashboard::dashboard_home`, `enrollment_repo` (`templates/dashboard/index.html`) | Single `tokio::try_join!` fetches stats, enrolled courses, and recent submissions concurrently. |
| `app/dashboard/curriculum/page.tsx`, `_components/CurriculumTimeline.tsx`, `app/data/curriculum/get-curriculum-timeline.ts` | Sequential `CORE` curriculum roadmap with course locking & lesson counts | `routes::dashboard::curriculum_roadmap`, `curriculum_repo::get_timeline` | Uses `/api/s3/file/{key}` (or optional presigned GET) consistently for thumbnails. |
| `app/dashboard/courses/[slug]/page.tsx`, `actions.ts`, `_components/EnrollmentAction.tsx`, `app/data/course/{get-course-by-slug,get-next-lesson}.ts`, `app/data/user/check-enrollment.ts` | Course overview, curriculum prerequisite check, `enrollUser` action | `routes::courses::{course_detail, enroll_course}`, `enrollment_repo` | Fixes prerequisite check to use `user.selectedCurriculumId` + `ACTIVE` + `CORE` order instead of `findFirst({ division })`. |
| `app/dashboard/courses/[slug]/learn/layout.tsx`, `[lessonId]/page.tsx`, `[lessonId]/actions.ts`, `_components/{CourseSidebar,CourseContent,LearnLayoutWrapper,LessonItem,LessonMainWrapper}.tsx`, `app/data/course/get-course-sidebar-data.ts`, `hooks/{use-course-progress,use-zen-mode,use-confetti}.ts` | Lesson sidebar, sequential lesson lock enforcement, TipTap viewer, `markAsCompleted`, course completion confetti modal, Zen mode | `routes::courses::{learn_lesson, mark_lesson_complete}`, `cerc-richtext::html`, `templates/layouts/learn_shell.html` | Builds explicit `/dashboard/courses/{slug}/learn/{next_id}` redirect URL; wraps completion in DB transaction with `completedAt IS NULL` guard. |
| `app/dashboard/submission/page.tsx`, `actions.ts`, `_components/{CreateSubmissionDialog,SubmissionTable}.tsx` | Paginated user submissions & `createSubmission` (`TASK` requires active enrollment; `PROJECT` independent; 1–10 links) | `routes::submissions::{list_submissions, create_submission}`, `submission_repo` | Inserts `Submission` + `SubmissionLink`s in single SQL transaction. |
| `app/dashboard/leaderboard/page.tsx`, `division/page.tsx`, `actions.ts`, `_components/LeaderboardTable.tsx` | Global Top 20 (`MEMBER`+`USER`) & Division Top 15 (`MEMBER` only) + current user's rank | `routes::leaderboard::{global, division}`, `leaderboard_repo`, `moka` cache (30s) | Replaces `updatedAt < new Date()` tie-breaker bug with SQL `ROW_NUMBER() OVER (ORDER BY "totalPoints" DESC, "updatedAt" ASC)`. |

### C. Admin & Mentor Portal (`/admin/*`)

| Current Next.js File | Route / Purpose | Target Rust Module / Asset | Notes |
|---|---|---|---|
| `app/admin/layout.tsx`, `components/sidebar/{app-sidebar,nav-main,nav-secondary,nav-user,site-header,section-cards,chart-area-interactive}.tsx` | Admin/Mentor shell, role-filtered sidebar (hides Curriculum & Logs from Mentors), stats cards, 30d chart | `MentorUser` / `AdminUser` extractors, `templates/layouts/app_shell.html`, `frontend/src/charts.ts` | Enforces `MentorUser` directly at router level (fixes unguarded `AdminLayout`). |
| `app/admin/page.tsx`, `app/data/admin/{admin-get-dashboard-stats,admin-get-enrollment-stats,admin-get-recent-courses}.ts` | Admin dashboard stats (`moka` 60s), 30-day enrollment chart, 3 recent courses | `routes::admin::overview::index`, `admin_repo` | Parallel `tokio::try_join!` queries. |
| `app/admin/courses/page.tsx`, `_components/AdminCourseCard.tsx`, `app/data/admin/admin-get-courses.ts` | Course list (`ADMIN`: all; `MENTOR`: own division) | `routes::admin::courses::list` | Uses `MentorUser`. |
| `app/admin/courses/create/page.tsx`, `actions.ts`, `_components/CreateCourseForm.tsx` | Create course (slugify, TipTap description, S3 image, `ADMIN_LOG`) | `routes::admin::courses::{create_page, create_submit}` | Rate-limited (5/min); enforces `MentorUser` (`create/page.tsx` previously missed role check!); invalidates `admin-stats` cache. |
| `app/admin/courses/[courseId]/edit/page.tsx`, `actions.ts`, `_components/{EditCourseForm,CourseStructure,NewChapterModal,NewLessonModal,DeleteChapter,DeleteLesson,ExportCourseButton}.tsx`, `app/data/admin/admin-get-course.ts`, `export-course-to-markdown.ts` | Edit course metadata, reorder chapters/lessons via DnD, create/delete chapters/lessons with position re-indexing, admin-only Markdown export | `routes::admin::courses::{edit_page, update_course, reorder_chapters, reorder_lessons, create_chapter, delete_chapter, create_lesson, delete_lesson, export_markdown}`, `cerc-richtext::markdown`, `frontend/src/dnd.ts` | `export_markdown` returns `Content-Disposition: attachment; filename="...md"` directly via HTTP `GET`. |
| `app/admin/courses/[courseId]/delete/layout.tsx`, `page.tsx`, `action.ts` | Delete course confirmation & action (`ADMIN` or creator in same division) + `AdminLog` | `routes::admin::courses::{delete_confirm_page, delete_course}` | Optional S3 thumbnail cleanup (`fileKey`) noted in Section 5. |
| `app/admin/courses/[courseId]/[chapterId]/[lessonId]/page.tsx`, `actions.ts`, `_components/LessonForm.tsx`, `app/data/admin/admin-get-lesson.ts` | Edit lesson title & TipTap JSON content (`LessonEditor`), dirty-form guard | `routes::admin::courses::{lesson_edit_page, update_lesson}` | `frontend/src/tiptap-editor.ts` + `beforeunload` dirty check. |
| `app/admin/courses/[courseId]/preview/page.tsx`, `preview/learn/[lessonId]/{layout,page}.tsx`, `_components/*` | Admin/Mentor course & lesson preview (bypasses enrollment & lesson locking) | `routes::admin::courses::{preview_course, preview_lesson}` | Uses `cerc-richtext::html` SSR renderer; zero client TipTap bundle needed. |
| `app/admin/curriculum/page.tsx`, `actions.ts`, `[id]/design/page.tsx`, `_components/{CreateCurriculumDialog,CurriculumDesignBuilder,PoolCourseItem,SortableCourseItem}.tsx`, `app/data/course/get-all-courses.ts` | List curricula, create curriculum (5/min rate limit), design pool <-> canvas structure, archive curriculum | `routes::admin::curriculum::{list, create, archive, design_page, save_structure}`, `curriculum_admin_repo`, `frontend/src/dnd.ts` | Wires previously unwired `archiveCurriculum` dropdown button (`POST /admin/curriculum/:id/archive`). |
| `app/admin/users/page.tsx`, `actions.ts`, `_components/{UserTable,UserActions,UserTableSkeleton}.tsx`, `app/data/admin/users/admin-get-users.ts` | Paginated user table (search, status, division), change status/role, archive-gated delete (`ADMIN` only) + `AdminLog` | `routes::admin::users::{list, update_status, update_role, delete_user}` | Fixes `whereClause.OR` overwrite bug so `MENTOR` search remains division-scoped. |
| `app/admin/review/page.tsx`, `_components/{ReviewTable,ReviewTableSkeleton}.tsx`, `gradeSubmission` & `getAllSubmissionsForReview` in `app/dashboard/submission/actions.ts` | Filterable/sortable submissions review queue + modal grading (0–100) + atomic `totalPoints` increment + `AdminLog` | `routes::admin::review::{list, grade_submission}` | Atomic `UPDATE ... WHERE status = 'PENDING'` prevents double-scoring race condition; invalidates leaderboard cache. |
| `app/admin/leaderboard/page.tsx`, `division/page.tsx`, `division/client.tsx`, `division/_components/DivisionTabs.tsx` | Admin/Mentor global & per-division leaderboards (tabs for `ADMIN`) | `routes::admin::leaderboard::{global, division, division_tab_partial}` | HTMX partial swap replaces React `entriesCache` & client transition. |
| `app/admin/logs/page.tsx`, `_components/{LogsTable,LogsTableSkeleton}.tsx`, `app/data/admin/logs/get-logs.ts` | Paginated searchable `admin_log` audit viewer (`ADMIN` only) | `routes::admin::logs::list` | Uses `AdminUser` extractor. |

### D. S3 APIs, Shared UI Components & Hooks

| Current Next.js File | Purpose | Target Rust Module / Asset | Notes |
|---|---|---|---|
| `app/api/s3/upload/route.ts`, `lib/S3Client.ts` | Presigned S3 `PUT` URL (5MB, jpg/png/webp/gif, 5 req/min, `MENTOR`+) | `routes::s3::presign_upload`, `services::s3` | Returns JSON `{ presignedUrl, key }` to `uploader.ts` / `tiptap-editor.ts`. |
| `app/api/s3/delete/route.ts` | Delete object from S3 (5 req/min, `MENTOR`+) | `routes::s3::delete_object`, `services::s3` | Validates key non-empty / safe. |
| `app/api/s3/file/[...key]/route.ts`, `hooks/use-construct-url.ts` | Stream object from S3 with `Cache-Control: public, max-age=31536000, immutable` | `routes::s3::serve_file` (`/api/s3/file/*key`) | Rejects `..` path traversal; replaces `useConstructUrl` with Askama filter `{{ file_key\|s3_url }}`. |
| `components/rich-text-editor/*` (`CourseEditor`, `CourseMenubar`, `LessonEditor`, `LessonMenubar`, `TableControls`) | TipTap v3 rich-text editing & image paste/drop compression | `frontend/src/tiptap-editor.ts` | Mounted only on admin course/lesson edit pages. |
| `components/general/{RichTextRenderer,DivisionBadge,EmptyState,Pagination,UserAvatar}.tsx` | Shared display widgets | `cerc-richtext::html` + Askama macros (`templates/partials/macros.html`) | `UserAvatar` generates deterministic SVG beam avatars directly in Rust/Askama using `user.id` + division palette. |
| `components/file-uploader/{Uploader,RenderState}.tsx` | Dropzone upload UI | `frontend/src/uploader.ts` + Askama partial | Preserves 5MB image limit; drops dead `video` branch. |
| `hooks/{use-debounce,use-mobile,use-signout}.ts`, `lib/{cache,constants,types,zodSchemas,access-control,prisma/selects,utils/try-catch}.ts` | Client hooks & server utilities | Native HTMX (`hx-trigger="keyup changed delay:500ms"`), CSS breakpoints, `cerc-domain`, `moka` | Dead helpers omitted (see Section 5). |

### E. PostgreSQL Schema Mapping (`prisma/schema.prisma` -> `cerc-db`)

Preserve the existing PostgreSQL schema **verbatim** for zero-downtime data compatibility (all PK/FK IDs are `TEXT`; tables/columns use Prisma's quoted camelCase/PascalCase identifiers):

| Prisma Model (Postgres Table) | Target Rust Model (`cerc-domain`) | Repository (`cerc-db`) | Key Relationships & Indexes |
|---|---|---|---|
| `User` (`"user"`) | `User`, `AuthUser` | `auth_repo`, `admin_repo`, `leaderboard_repo` | Unique `email`, `nim`; FK `selectedCurriculumId -> Curriculum.id`. |
| `Session` (`"session"`) | `SessionRecord` | `auth_repo` | Unique `token`; FK `userId -> user.id` (`ON DELETE CASCADE`). |
| `Account` (`"account"`) | `AccountRecord` | `auth_repo` | Stores `providerId = 'credential'` & hashed `password`. |
| `Verification` (`"verification"`) | `VerificationRecord` | `auth_repo` (reserved) | Currently unused because `requireEmailVerification: false`. |
| `Curriculum` (`"Curriculum"`) | `Curriculum` | `curriculum_repo` | Unique `slug`; indexed on `division`. |
| `CurriculumCourse` (`"CurriculumCourse"`) | `CurriculumCourse` | `curriculum_repo` | Unique `(curriculumId, courseId)`; `type` (`CORE`/`ELECTIVE`), `order`. |
| `Course` (`"Course"`) | `Course` | `course_repo` | Unique `slug`; indexed `division`, `userId`, `status`. |
| `Chapter` (`"Chapter"`) | `Chapter` | `course_repo` | Indexed `(courseId, position)`; cascade delete. |
| `Lesson` (`"Lesson"`) | `Lesson` | `course_repo` | Indexed `(chapterId, position)`; cascade delete. |
| `Enrollment` (`"Enrollment"`) | `Enrollment` | `enrollment_repo` | Unique `(userId, courseId)`; `completedAt` marks course completion. |
| `LessonProgress` (`"LessonProgress"`) | `LessonProgress` | `enrollment_repo` | Unique `(userId, lessonId)`. |
| `Submission` (`"Submission"`) | `Submission` | `submission_repo` | Indexed `userId`, `courseId`, `division`, `status`. |
| `SubmissionLink` (`"SubmissionLink"`) | `SubmissionLink` | `submission_repo` | FK `submissionId` cascade delete. |
| `AdminLog` (`"admin_log"`) | `AdminLog` | `admin_repo` | Indexed `userId`, `action`, `createdAt`. |

---

## 4. Ordered Implementation Plan

Each stage must compile (`cargo check --workspace`), pass `cargo clippy --workspace -- -D warnings`, and run cleanly before starting the next.

### Stage 0: Core Foundation
1. Initialize Cargo workspace (`Cargo.toml`) and crates `cerc-domain`, `cerc-richtext`, `cerc-db`, `cerc-web`.
2. Implement `cerc-domain`: all 10 enums, `ROLE_LEVELS`, `rbac` helpers, `DomainError`, and validation DTOs.
3. Implement `cerc-web::config` validating all required env vars (`DATABASE_URL`, `BETTER_AUTH_SECRET`, `BETTER_AUTH_URL`, `NEXT_PUBLIC_APP_URL`, `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `AWS_ENDPOINT_URL_S3`, `AWS_REGION`, `NEXT_PUBLIC_S3_BUCKET_NAME_IMAGES`) plus optional `HOST`/`PORT`.
4. Implement `cerc-db` pool bootstrap (`sqlx::PgPoolOptions`) and all `#[derive(sqlx::Type)]` PostgreSQL enum bindings against existing DB schema.
5. Set up `tracing-subscriber`, `AppState`, `AppError`, `GET /health` DB readiness probe, static asset serving (`static/`), and the Tailwind CSS v4 + Vite build pipeline (`frontend/css/app.css` -> `static/assets/app.css`).

### Stage 1: Auth, Session Middleware & Onboarding State Machine
1. Implement `services::password` (verify legacy `better-auth` `scrypt` `salt:hash` passwords and hash new passwords with `argon2`, transparently upgrading on login) and `services::cookie` (HMAC-SHA256 signed cookies compatible with or migrating from `better-auth.session_token`).
2. Implement `cerc-db::auth_repo` (single joined session+user+curriculum lookup; transactional user+account+session creation with trimmed `nim` uniqueness).
3. Implement `middleware::auth` (`AuthContext` extension cache + `OptionalUser`, `AuthenticatedUser`, `PendingGateUser`, `VerifiedUser`, `MentorUser`, `AdminUser` extractors) and `middleware::rate_limit` (`governor` signup rate limit 5 req / 2m + email validation + disposable domain check).
4. Build routes & Askama templates for `/login`, `/register`, `/logout`, `/waiting-approval`, `/rejected`, `/select-curriculum`, `/not-admin`, and custom 404/500 pages.

### Stage 2: Rich-Text Engine, Learner Dashboard & Sequential Learning
1. Implement `cerc-richtext::html` (ProseMirror JSON AST walker supporting headings, paragraphs, text marks, `textStyle` font/size/line-height, text-align, lists, blockquotes, code blocks, tables, images, and YouTube embeds, passed through `ammonia`).
2. Implement `cerc-db::{curriculum_repo, enrollment_repo}` for dashboard stats, enrolled courses + progress calculation, curriculum `CORE` timeline, course detail, prerequisite-checked enrollment, and lesson locking.
3. Implement `routes::dashboard` (`/`, `/dashboard`, `/dashboard/curriculum`) and `routes::courses` (`/dashboard/courses/:slug`, `POST .../enroll`, `/dashboard/courses/:slug/learn/:lessonId`, `POST .../complete`).
4. Add `frontend/src/main.ts` support for Zen mode toggle, light/dark theme persistence, and `HX-Trigger: courseCompleted` confetti modal.

### Stage 3: Submissions, Atomic Grading & Leaderboards
1. Implement `cerc-db::submission_repo` and `cerc-db::leaderboard_repo` (including window-function `RANK()` SQL queries for tie-breaking).
2. Implement `routes::submissions` (`/dashboard/submission` paginated table + create `TASK`/`PROJECT` with links) and `routes::leaderboard` (`/dashboard/leaderboard`, `/dashboard/leaderboard/division`) backed by `moka` 30s TTL cache.
3. Implement `routes::admin::review` (`/admin/review` status/sort filters + HTMX modal + atomic `UPDATE "Submission" ... WHERE status = 'PENDING'` grading transaction incrementing `user.totalPoints`, writing `admin_log`, and invalidating leaderboard cache).

### Stage 4: S3 Media Pipeline & Admin Course/Lesson Studio
1. Implement `services::s3` and `routes::s3` (`POST /api/s3/upload` presigned PUT, `GET /api/s3/file/*key` stream proxy, `DELETE /api/s3/delete`), rate-limited at 5 req/min for `MentorUser`.
2. Build Vite JS islands `frontend/src/uploader.ts` (drag-drop XHR upload + delete), `frontend/src/tiptap-editor.ts` (`CourseEditor` + `LessonEditor` with WebP image paste/drop compression), `frontend/src/dnd.ts` (SortableJS), and `frontend/src/charts.ts` (Chart.js 30-day enrollment bar).
3. Implement `cerc-richtext::markdown` for YAML frontmatter + course/chapter/lesson Markdown serialization.
4. Implement `routes::admin::overview` (`/admin` with `moka` 60s stats cache) and `routes::admin::courses` (`/admin/courses`, `create`, `edit`, `delete`, chapter/lesson CRUD + DnD reorder endpoints, lesson editor, preview, preview learn, and `/admin/courses/:id/export`).

### Stage 5: Admin Curriculum Builder, User Management, Logs & Leaderboards
1. Implement `routes::admin::curriculum` (`/admin/curriculum`, create curriculum, wire `archiveCurriculum` atomically clearing `user.selectedCurriculumId`, and `/admin/curriculum/:id/design` SortableJS dual-panel structure saver).
2. Implement `routes::admin::users` (`/admin/users` debounced HTMX search/filter keeping mentor division constraints intact, status/role updates, and `ARCHIVED`-gated deletion).
3. Implement `routes::admin::logs` (`/admin/logs` `AdminUser`-only audit log search & pagination) and `routes::admin::leaderboard` (`/admin/leaderboard` + division tabs).

### Stage 6: Verification & Cutover Hardening
1. Unit tests in `cerc-domain` (role levels, division checks, validation) and `cerc-richtext` (HTML sanitization, XSS stripping, YouTube URL allowlisting, Markdown output).
2. Integration tests (`#[sqlx::test]`) verifying concurrent `grade_submission` (no double points), concurrent `mark_as_completed` (`completedAt` preserved), mentor user-search division scoping, and `Course`/`Chapter` cascading reorders.
3. HTTP router tests (`tower::ServiceExt::oneshot`) verifying the full onboarding/auth redirect matrix across all roles and statuses.

---

## 5. Edge Cases, Dead Code & Gaps to Watch Out For

### A. Confirmed Bugs & Race Conditions in Current Next.js App (Fix During Port)
1. **Mentor user search division bypass (`app/data/admin/users/admin-get-users.ts`):** When a `MENTOR` sets `searchQuery`, `whereClause.OR = [...]` overwrites the earlier `whereClause.OR = [{ division: user.division }, { division: null }]` filter, leaking users from other divisions. *Fix:* combine `(division = $1 OR division IS NULL) AND (name ILIKE $2 OR email ILIKE $2 OR nim ILIKE $2)` in SQL.
2. **Double-award points race (`app/dashboard/submission/actions.ts` -> `gradeSubmission`):** Checks `submission.status === "REVIEWED"` before starting `$transaction`. Concurrent requests can both pass and double-increment `user.totalPoints`. *Fix:* `UPDATE "Submission" SET status='REVIEWED', ... WHERE id = $1 AND status = 'PENDING' RETURNING "userId"` inside the transaction; only increment points if 1 row updated.
3. **Enrollment prerequisite lookup uses arbitrary curriculum (`app/dashboard/courses/[slug]/actions.ts` -> `enrollUser`):** Queries `prisma.curriculum.findFirst({ where: { division: user.division } })` instead of `user.selectedCurriculumId`, and ignores `status = 'ACTIVE'` and `type = 'CORE'`. *Fix:* query against `user.selectedCurriculumId` (`ACTIVE` curriculum) and `type = 'CORE'`.
4. **Course completion timestamp overwrite (`app/dashboard/courses/[slug]/learn/[lessonId]/actions.ts` -> `markAsCompleted`):** Updates `enrollment.completedAt = new Date()` even if already completed, and checks counts outside a transaction. *Fix:* transactionally guard with `AND "completedAt" IS NULL`.
5. **Leaderboard tie-breaker bug (`app/dashboard/leaderboard/actions.ts`):** Uses `updatedAt: { lt: new Date() }` (current time) and cached `session.user.totalPoints` instead of the user's fresh DB row. *Fix:* compute exact position with SQL `ROW_NUMBER() OVER (ORDER BY "totalPoints" DESC, "updatedAt" ASC)`.
6. **`AdminLayout` & `create/page.tsx` missing role guards (`app/admin/layout.tsx`, `app/admin/courses/create/page.tsx`):** `AdminLayout` calls `requireSession()` without `{ minRole: "MENTOR" }`, and `create/page.tsx` only checks `!user.role`; `admin/review/page.tsx` and `admin/leaderboard/**` redirect unauthorized users to `/admin` (causing a potential loop if `proxy.ts` is bypassed). *Fix:* enforce `MentorUser` / `AdminUser` directly on every `/admin` route group.
7. **Relative redirect in `CourseContent.tsx`:** `router.push(result.nextLessonId)` relies on Next.js sibling route resolution. *Fix:* construct full `/dashboard/courses/{slug}/learn/{nextLessonId}` URLs explicitly.
8. **`admin/curriculum/page.tsx` unwired archive button:** `archiveCurriculum` exists in `actions.ts`, but the "Arsipkan" `DropdownMenuItem` has no click handler. *Fix:* wire `POST /admin/curriculum/{id}/archive` with HTMX confirmation.
9. **TipTap extension divergence:** `CourseEditor`, `RichTextRenderer`, and `exportCourseToMarkdown` omit `Image` and `Youtube` extensions that `LessonEditor`, `CourseContent`, and `AdminLessonContent` enable. *Fix:* `cerc-richtext` supports all node types uniformly.

### B. Intentional Decisions Needed / Gaps Observed
* **S3 Image URL inconsistency & orphaned objects:** Course thumbnails serve via unauthenticated `/api/s3/file/{key}` (proxying S3), whereas `LessonEditor.tsx` embeds direct `https://{bucket}.t3.storage.dev/{key}` URLs into lesson JSON. Also `deleteCourse` does not delete `course.fileKey` from S3, and `/api/s3/file/[...key]` has no auth check. Decide whether to keep `/api/s3/file/*` unauthenticated for `<img>` compatibility or protect non-public assets.
* **Admin Dashboard mentor scoping ambiguity:** `adminGetCourses`, `getUsers`, and `getAllSubmissionsForReview` scope data to a `MENTOR`'s division, whereas `adminGetDashboardStats`, `adminGetEnrollmentStats`, and `adminGetRecentCourses` return global cross-division data. Confirm whether `/admin` stats should stay global or be division-scoped for mentors.
* **Legacy `better-auth` DB cutover:**
  - Verify exact `account.password` scrypt parameters (`salt:hex_hash`, `N=16384, r=16, p=1, dkLen=64`) against live DB rows before cutover so existing users can log in seamlessly.
  - Existing browser cookies (`better-auth.session_token`) either require HMAC verification parity with `better-auth`'s cookie format or a one-time re-login upon cutover.
* **Environment variables discrepancy:**
  - `.env` defines `NEXT_PUBLIC_APP_URL` and `ARCJET_ENV` which are NOT in `lib/env.ts` (`NEXT_PUBLIC_APP_URL` is used in `app/layout.tsx`).
  - `lib/env.ts` requires `AWS_ENDPOINT_URL_IAM`, which is unused anywhere in the codebase (`lib/S3Client.ts` only uses `AWS_ENDPOINT_URL_S3`).
  - `ARCJET_KEY` / `ARCJET_ENV` can be retired once replaced by `governor` + email validation.
* **Dead code & unused dependencies to drop (do not port):**
  - Unused exports: `lib/access-control.ts` (`checkDivisionAccess`, `canManageCourse`), `lib/constants.ts` (`COURSE_STATUS_LABELS`, `ENROLLMENT_STATUS_LABELS`, `"GLOBAL"` in `DIVISION_LABELS`), `lib/prisma/selects.ts` (`courseBaseSelect`, `courseCardSelect`, `courseWithChaptersSelect`), `app/data/auth/require-session.ts` (`getOptionalSession`), `app/data/user/check-enrollment.ts` (`isUserActivelyEnrolled`), `app/dashboard/courses/[slug]/actions.ts` (`enrollAndRedirect`), `app/dashboard/leaderboard/actions.ts` (`getAllDivisions`), `app/dashboard/submission/actions.ts` (`getSubmissionDetail`).
  - Unused UI/deps: `dompurify` (replaced server-side by `ammonia`), `DashboardAppSidebar.tsx` `navClouds` + `#` `navSecondary` placeholders, `Uploader.tsx` `fileTypeAccepted: "video"` branch (rejected by `/api/s3/upload`), `/api/uploadthing` check in `proxy.ts`, and `prisma/seed.ts` reference in `prisma.config.ts` (absent/gitignored).
  - **Test coverage gap:** The current Next.js codebase has zero automated unit/integration/E2E tests; Stage 6 introduces full coverage from scratch.

---

## 6. Sub-Agent Wave & File Ownership Plan

To allow parallel sub-agent execution without merge conflicts or shared-file contention, **Wave 0** establishes all shared workspace files, traits, extractors, database enum bindings, cache containers, layout shells, and empty route stubs upfront. Every slice in **Waves 1–3** then works inside **strictly disjoint files/directories** and exposes pre-registered public interfaces.

### Wave Execution Graph

```text
Wave 0 (Sequential: Core Foundation & Module/Router Stubs)
  ├──► Wave 1 (Parallel): Slice 1A (Auth/Onboarding) | Slice 1B (cerc-richtext) | Slice 1C (S3 + JS Islands)
  │         │
  │         ├──► Wave 2 (Parallel): Slice 2A (Learner Dashboard/Learn) | Slice 2B (Submissions/Review) | Slice 2C (Leaderboards)
  │         └──► Wave 3 (Parallel): Slice 3A (Admin Courses/Preview)  | Slice 3B (Admin Curricula)     | Slice 3C (Admin Overview/Users/Logs)
  └──────────────────────────┴──────────────────────────────────────────────────────────────────────────┴──► Wave 4 (Sequential: Tests & Verification)
```

*(Waves 2 and 3 depend only on Wave 0 + Wave 1; if running up to 6 sub-agents concurrently, Waves 2 and 3 can even execute together because all 6 slices own completely disjoint files.)*

---

### Wave 0 — Core Foundation (Sequential, Single Sub-Agent)
- **Keep Wave 0 concrete & sub-agent friendly:** Follow `ARCHITECTURE_PLAN.md` strictly. Prefer concrete structs (e.g., `PgPool` directly inside `AppState`) and straightforward functions over heavy generic trait hierarchies or unnecessary `Box<dyn ...>` abstractions, so downstream sub-agents can consume Wave 0 types with minimal boilerplate.
- **Stop after Wave 0:** Once `cargo check` passes cleanly for Wave 0, STOP and output a concise interface cheat-sheet (exact paths and signatures of `AppState`, `AppError`, DB helpers, and the auth extractor) so the next session can run Waves 1..N cleanly.

* **Goal:** Create compilable Cargo workspace, shared domain enums/RBAC/validation, DB connection pool + Postgres enum types + shared `audit` helper, `AppState` (including `moka` cache slots & invalidation methods), `AppError`, Tailwind v4 + Vite toolchain, Askama layout shells, and stub modules in `cerc-db/src/lib.rs` and `cerc-web/src/routes/mod.rs` so downstream slices never edit shared wiring files.
* **Owned Files/Folders:**
  * `Cargo.toml`, `.env.example`, `package.json`, `vite.config.ts`, `migrations/20261114154104_init.sql`
  * `frontend/css/app.css`, `frontend/src/main.ts` (theme toggle, zen mode, generic `HX-Trigger: confetti` handler), `static/*` (copied icons/manifest/logos; `static/assets/` reserved for Vite/Tailwind output)
  * `crates/cerc-domain/**` (`Cargo.toml`, `src/{lib,enums,rbac,models,validation,error}.rs`)
  * `crates/cerc-db/Cargo.toml`, `crates/cerc-db/src/{lib,types,audit}.rs` + empty module stubs for `auth_repo.rs`, `course_repo.rs`, `curriculum_repo.rs`, `curriculum_admin_repo.rs`, `enrollment_repo.rs`, `submission_repo.rs`, `leaderboard_repo.rs`, `admin_repo.rs`
  * `crates/cerc-web/Cargo.toml`, `crates/cerc-web/build.rs`
  * `crates/cerc-web/src/{main,config,state,error}.rs`, `crates/cerc-web/src/middleware/mod.rs` (pre-declares `auth`, `rate_limit` stubs), `crates/cerc-web/src/services/mod.rs` (pre-declares `password`, `cookie`, `s3` stubs), `crates/cerc-web/src/routes/mod.rs`, `crates/cerc-web/src/routes/admin/mod.rs` + empty `pub fn router() -> Router<AppState>` stubs in slice route files
  * `crates/cerc-web/templates/layouts/{base,auth,pending,app_shell}.html`, `crates/cerc-web/templates/partials/macros.html`, `crates/cerc-web/templates/errors/{404,500,not_admin}.html`
* **Exact Next.js Source Files to Read:**
  * `package.json`, `next.config.ts`, `tsconfig.json`, `postcss.config.mjs`, `components.json`, `prisma.config.ts`
  * `prisma/schema.prisma`, `prisma/migrations/20261114154104_init/migration.sql`
  * `lib/env.ts`, `lib/db.ts`, `lib/constants.ts`, `lib/types.ts`, `lib/zodSchemas.ts`, `lib/access-control.ts`, `lib/cache.ts`, `lib/utils.ts`
  * `app/layout.tsx`, `app/globals.css`, `app/manifest.json`, `app/error.tsx`, `app/not-found.tsx`, `app/not-admin/page.tsx`
  * `components/general/{DivisionBadge,EmptyState,Pagination,UserAvatar}.tsx`
  * `components/sidebar/{app-sidebar,nav-main,nav-user,site-header}.tsx`
* **Public Interface Exposed:**
  * `cerc_domain::{enums::*, rbac::*, models::*, validation::*, error::DomainError}`
  * `cerc_db::{init_pool(&str) -> Result<PgPool>, types::*, audit::insert_admin_log<'e, E>(executor: E, user_id: &str, action: &str, entity: &str, details: Option<&str>)}`
  * `cerc_web::config::Config`, `cerc_web::state::AppState` (fields: `db: PgPool`, `config: Config`, `s3: S3Service`, `leaderboard_cache`, `admin_stats_cache`, rate limiters; methods: `invalidate_leaderboard()`, `invalidate_admin_stats()`)
  * `cerc_web::error::{AppError, HtmlTemplate<T>}`
  * `cerc_web::routes::build_router(AppState) -> Router` (pre-mounting all slice routers + `/health` + `/not-admin` + `/static` + 404 fallback)

---

### Wave 1 — Foundation Vertical Slices (Parallel)

#### Slice 1A: Auth, Sessions, Rate Limiting & Onboarding State Machine
* **Owned Files/Folders:**
  * `crates/cerc-db/src/auth_repo.rs`
  * `crates/cerc-web/src/services/{password,cookie}.rs`
  * `crates/cerc-web/src/middleware/{auth,rate_limit}.rs`
  * `crates/cerc-web/src/routes/{auth,pending}.rs`
  * `crates/cerc-web/templates/auth/**`
  * `crates/cerc-web/templates/pending/**`
* **Exact Next.js Source Files to Read:**
  * `proxy.ts`
  * `lib/auth.ts`, `lib/auth-client.ts`, `lib/arcjet.ts`, `lib/access-control.ts`
  * `app/api/auth/[...all]/route.ts`
  * `app/data/auth/require-session.ts`, `app/data/curriculum/get-curriculum-by-division.ts`
  * `app/(auth)/layout.tsx`, `app/(auth)/login/page.tsx`, `app/(auth)/login/_components/LoginForm.tsx`
  * `app/(auth)/register/page.tsx`, `app/(auth)/register/_components/SignUpForm.tsx`
  * `app/(pending)/layout.tsx`, `app/(pending)/waiting-approval/page.tsx`, `app/(pending)/waiting-approval/_components/LogoutButton.tsx`, `app/(pending)/rejected/page.tsx`
  * `app/(pending)/select-curriculum/{page.tsx,actions.ts}`, `app/(pending)/select-curriculum/_components/CurriculumSelectionForm.tsx`
  * `hooks/use-signout.ts`
* **Public Interface:**
  * `cerc_db::auth_repo::{find_auth_user_by_token, find_login_credentials, create_user_with_credential, create_session, delete_session, list_active_curricula_by_division, select_user_curriculum}`
  * `cerc_web::services::password::{verify_password, hash_password, needs_rehash}`
  * `cerc_web::services::cookie::{sign_session_cookie, verify_session_cookie, build_session_cookie, clear_session_cookie}`
  * `cerc_web::middleware::auth::{auth_context_layer, OptionalUser, AuthenticatedUser, PendingGateUser, VerifiedUser, MentorUser, AdminUser}`
  * `cerc_web::middleware::rate_limit::{RateLimiter, validate_signup_email}`
  * `cerc_web::routes::auth::router() -> Router<AppState>`
  * `cerc_web::routes::pending::router() -> Router<AppState>`

#### Slice 1B: Pure-Rust Rich-Text HTML & Markdown Engine (`cerc-richtext`)
* **Owned Files/Folders:**
  * `crates/cerc-richtext/Cargo.toml`
  * `crates/cerc-richtext/src/{lib,ast,html,markdown}.rs`
* **Exact Next.js Source Files to Read:**
  * `components/general/RichTextRenderer.tsx`
  * `components/rich-text-editor/{CourseEditor,LessonEditor}.tsx`
  * `app/dashboard/courses/[slug]/learn/[lessonId]/_components/CourseContent.tsx`
  * `app/admin/courses/[courseId]/preview/learn/[lessonId]/_components/AdminLessonContent.tsx`
  * `app/data/admin/export-course-to-markdown.ts`
  * `types/tiptap-table.d.ts`
* **Public Interface:**
  * `cerc_richtext::CourseExportInput` (+ `ChapterExportInput`, `LessonExportInput`)
  * `cerc_richtext::render_prosemirror_html(raw: Option<&str>) -> String`
  * `cerc_richtext::is_content_empty(raw: Option<&str>) -> bool`
  * `cerc_richtext::prosemirror_to_markdown(raw: Option<&str>) -> String`
  * `cerc_richtext::export_course_markdown(course: &CourseExportInput, exported_by: &str) -> (String, String)`

#### Slice 1C: S3 Media Pipeline & Frontend Vite JS Islands
* **Owned Files/Folders:**
  * `crates/cerc-web/src/services/s3.rs`
  * `crates/cerc-web/src/routes/s3.rs`
  * `frontend/src/{uploader,tiptap-editor,dnd,charts}.ts`
* **Exact Next.js Source Files to Read:**
  * `lib/S3Client.ts`, `lib/env.ts`, `next.config.ts`
  * `app/api/s3/upload/route.ts`, `app/api/s3/delete/route.ts`, `app/api/s3/file/[...key]/route.ts`
  * `hooks/use-construct-url.ts`
  * `components/file-uploader/{Uploader,RenderState}.tsx`
  * `components/rich-text-editor/{CourseEditor,CourseMenubar,LessonEditor,LessonMenubar,TableControls}.tsx`
  * `app/admin/courses/[courseId]/edit/_components/CourseStructure.tsx`
  * `app/admin/curriculum/_components/CurriculumDesignBuilder.tsx`
  * `components/sidebar/chart-area-interactive.tsx`
* **Public Interface:**
  * `cerc_web::services::s3::{S3Service, PresignedUpload}` (`new_from_config`, `presign_put`, `get_object_stream`, `delete_object`)
  * `cerc_web::routes::s3::router() -> Router<AppState>` (mounts `/api/s3/upload`, `/api/s3/delete`, `/api/s3/file/*key`)
  * Frontend bundle contracts (`data-uploader`, `data-tiptap-editor`, `data-dnd-course`, `data-dnd-curriculum`, `data-enrollment-chart`)

---

### Wave 2 — Learner & Shared Analytics Vertical Slices (Parallel after Wave 1)

#### Slice 2A: Learner Dashboard, Curriculum Roadmap & Sequential Learning
* **Owned Files/Folders:**
  * `crates/cerc-db/src/{curriculum_repo,enrollment_repo}.rs`
  * `crates/cerc-web/src/routes/{dashboard,courses}.rs`
  * `crates/cerc-web/templates/layouts/learn_shell.html`
  * `crates/cerc-web/templates/dashboard/{index,curriculum}.html`
  * `crates/cerc-web/templates/courses/**`
* **Exact Next.js Source Files to Read:**
  * `app/dashboard/layout.tsx`, `app/dashboard/page.tsx`
  * `app/dashboard/_components/{DashboardAppSidebar,DashboardHeader,EnrolledCoursesSection,RecentActivity,CourseProgressCard,DashboardSkeletons}.tsx`
  * `app/data/user/{get-dashboard-stats,get-enrolled-courses,get-recent-submissions,check-enrollment}.ts`
  * `app/dashboard/curriculum/page.tsx`, `app/dashboard/curriculum/_components/CurriculumTimeline.tsx`, `app/data/curriculum/get-curriculum-timeline.ts`
  * `app/dashboard/courses/[slug]/{page.tsx,actions.ts}`, `app/dashboard/courses/[slug]/_components/EnrollmentAction.tsx`
  * `app/data/course/{get-course-by-slug,get-course-sidebar-data,get-next-lesson}.ts`
  * `app/dashboard/courses/[slug]/learn/layout.tsx`, `app/dashboard/courses/[slug]/learn/[lessonId]/{page.tsx,actions.ts}`
  * `app/dashboard/courses/[slug]/learn/[lessonId]/_components/{CourseContent,CourseSidebar,LearnLayoutWrapper,LessonItem,LessonMainWrapper}.tsx`
  * `hooks/{use-course-progress,use-zen-mode,use-confetti}.ts`
* **Public Interface:**
  * `cerc_db::curriculum_repo::get_learner_timeline`
  * `cerc_db::enrollment_repo::{get_dashboard_stats, get_enrolled_courses, get_recent_submissions, get_published_course_by_slug, get_next_lesson_id, enroll_user_with_prereq, get_course_sidebar_data, get_lesson_with_lock_check, mark_lesson_completed}`
  * `cerc_web::routes::dashboard::router() -> Router<AppState>`
  * `cerc_web::routes::courses::router() -> Router<AppState>`

#### Slice 2B: Submissions & Mentor Review Queue
* **Owned Files/Folders:**
  * `crates/cerc-db/src/submission_repo.rs`
  * `crates/cerc-web/src/routes/submissions.rs`
  * `crates/cerc-web/src/routes/admin/review.rs`
  * `crates/cerc-web/templates/dashboard/submission.html`
  * `crates/cerc-web/templates/admin/review.html`
  * `crates/cerc-web/templates/partials/submissions/**`
* **Exact Next.js Source Files to Read:**
  * `app/dashboard/submission/{page.tsx,actions.ts}`
  * `app/dashboard/submission/_components/{CreateSubmissionDialog,SubmissionTable}.tsx`
  * `app/admin/review/page.tsx`, `app/admin/review/_components/{ReviewTable,ReviewTableSkeleton}.tsx`
* **Public Interface:**
  * `cerc_db::submission_repo::{list_user_submissions, list_enrolled_course_options, create_submission, list_review_submissions, grade_submission_atomic}`
  * `cerc_web::routes::submissions::router() -> Router<AppState>`
  * `cerc_web::routes::admin::review::router() -> Router<AppState>`

#### Slice 2C: Global & Division Leaderboards (Learner + Admin Views)
* **Owned Files/Folders:**
  * `crates/cerc-db/src/leaderboard_repo.rs`
  * `crates/cerc-web/src/routes/leaderboard.rs`
  * `crates/cerc-web/src/routes/admin/leaderboard.rs`
  * `crates/cerc-web/templates/dashboard/leaderboard.html`
  * `crates/cerc-web/templates/admin/leaderboard.html`
  * `crates/cerc-web/templates/partials/leaderboard/**`
* **Exact Next.js Source Files to Read:**
  * `app/dashboard/leaderboard/{page.tsx,actions.ts}`, `app/dashboard/leaderboard/division/page.tsx`, `app/dashboard/leaderboard/_components/LeaderboardTable.tsx`
  * `app/admin/leaderboard/page.tsx`, `app/admin/leaderboard/division/{page.tsx,client.tsx}`, `app/admin/leaderboard/division/_components/DivisionTabs.tsx`
  * `lib/cache.ts`, `lib/constants.ts`
* **Public Interface:**
  * `cerc_db::leaderboard_repo::{get_global_leaderboard, get_division_leaderboard}`
  * `cerc_web::routes::leaderboard::router() -> Router<AppState>`
  * `cerc_web::routes::admin::leaderboard::router() -> Router<AppState>`

---

### Wave 3 — Admin Management Vertical Slices (Parallel after Wave 1)

#### Slice 3A: Admin Course, Chapter, Lesson Studio, Preview & Markdown Export
* **Owned Files/Folders:**
  * `crates/cerc-db/src/course_repo.rs`
  * `crates/cerc-web/src/routes/admin/courses.rs`
  * `crates/cerc-web/templates/admin/courses/**`
* **Exact Next.js Source Files to Read:**
  * `app/data/admin/{admin-get-course,admin-get-courses,admin-get-lesson,export-course-to-markdown}.ts`
  * `lib/prisma/selects.ts`, `lib/zodSchemas.ts`
  * `app/admin/courses/page.tsx`, `app/admin/courses/_components/AdminCourseCard.tsx`
  * `app/admin/courses/create/{page.tsx,actions.ts}`, `app/admin/courses/create/_components/CreateCourseForm.tsx`
  * `app/admin/courses/[courseId]/edit/{page.tsx,actions.ts}`, `app/admin/courses/[courseId]/edit/_components/{CourseStructure,DeleteChapter,DeleteLesson,EditCourseForm,ExportCourseButton,NewChapterModal,NewLessonModal}.tsx`
  * `app/admin/courses/[courseId]/delete/{layout.tsx,page.tsx,action.ts}`
  * `app/admin/courses/[courseId]/[chapterId]/[lessonId]/{page.tsx,actions.ts}`, `app/admin/courses/[courseId]/[chapterId]/[lessonId]/_components/LessonForm.tsx`
  * `app/admin/courses/[courseId]/preview/page.tsx`, `app/admin/courses/[courseId]/preview/learn/[lessonId]/{layout.tsx,page.tsx}`
  * `app/admin/courses/[courseId]/preview/learn/[lessonId]/_components/{AdminCourseSidebar,AdminLearnLayoutClient,AdminLessonContent,AdminLessonItem,AdminLessonWrapper,PreviewModeBanner}.tsx`
* **Public Interface:**
  * `cerc_db::course_repo::{list_admin_courses, get_admin_course, get_admin_lesson, create_course, update_course, delete_course, create_chapter, delete_chapter_and_reindex, reorder_chapters, create_lesson, update_lesson, delete_lesson_and_reindex, reorder_lessons, get_course_for_export}`
  * `cerc_web::routes::admin::courses::router() -> Router<AppState>`

#### Slice 3B: Admin Curriculum Management & Drag-and-Drop Structure Builder
* **Owned Files/Folders:**
  * `crates/cerc-db/src/curriculum_admin_repo.rs`
  * `crates/cerc-web/src/routes/admin/curriculum.rs`
  * `crates/cerc-web/templates/admin/curriculum/**`
* **Exact Next.js Source Files to Read:**
  * `app/admin/curriculum/{page.tsx,actions.ts}`, `app/admin/curriculum/[id]/design/page.tsx`
  * `app/admin/curriculum/_components/{CreateCurriculumDialog,CurriculumDesignBuilder,PoolCourseItem,SortableCourseItem}.tsx`
  * `app/data/course/get-all-courses.ts`
* **Public Interface:**
  * `cerc_db::curriculum_admin_repo::{list_curricula, create_curriculum, archive_curriculum, get_curriculum_design_data, replace_curriculum_structure}`
  * `cerc_web::routes::admin::curriculum::router() -> Router<AppState>`

#### Slice 3C: Admin Overview Dashboard, User Management & Audit Logs
* **Owned Files/Folders:**
  * `crates/cerc-db/src/admin_repo.rs`
  * `crates/cerc-web/src/routes/admin/{overview,users,logs}.rs`
  * `crates/cerc-web/templates/admin/{index,users,logs}.html`
  * `crates/cerc-web/templates/partials/admin_users/**`
  * `crates/cerc-web/templates/partials/admin_logs/**`
* **Exact Next.js Source Files to Read:**
  * `app/admin/layout.tsx`, `app/admin/page.tsx`
  * `components/sidebar/{app-sidebar,nav-main,nav-secondary,nav-user,section-cards,chart-area-interactive}.tsx`
  * `app/data/admin/{admin-get-dashboard-stats,admin-get-enrollment-stats,admin-get-recent-courses}.ts`
  * `app/admin/users/{page.tsx,actions.ts}`, `app/admin/users/_components/{UserActions,UserTable,UserTableSkeleton}.tsx`, `app/data/admin/users/admin-get-users.ts`
  * `app/admin/logs/page.tsx`, `app/admin/logs/_components/{LogsTable,LogsTableSkeleton}.tsx`, `app/data/admin/logs/get-logs.ts`
  * `hooks/use-debounce.ts`
* **Public Interface:**
  * `cerc_db::admin_repo::{get_dashboard_stats, get_enrollment_stats_30d, get_recent_courses, list_users, update_user_status, update_user_role, delete_archived_user, list_admin_logs}`
  * `cerc_web::routes::admin::overview::router() -> Router<AppState>`
  * `cerc_web::routes::admin::users::router() -> Router<AppState>`
  * `cerc_web::routes::admin::logs::router() -> Router<AppState>`

---

### Wave 4 — Integration, Concurrency Tests & Cutover Hardening (Sequential, Single Sub-Agent)

* **Owned Files/Folders:**
  * `crates/cerc-db/tests/**`
  * `crates/cerc-web/tests/**`
  * Final compilation/lint/bundle verification across workspace (`Cargo.lock`, `static/assets/*`)
* **Exact Next.js Source Files to Read:**
  * `proxy.ts`, `prisma/migrations/20261114154104_init/migration.sql` (for DB parity checks)
  * `app/dashboard/submission/actions.ts`, `app/dashboard/courses/[slug]/learn/[lessonId]/actions.ts`, `app/data/admin/users/admin-get-users.ts` (regression targets)
* **Public Interface / Exit Criteria:**
  * `cargo clippy --workspace --all-targets -- -D warnings` passes with 0 warnings.
  * `cargo test --workspace` passes (unit tests for RBAC + `cerc-richtext`, `#[sqlx::test]` concurrency/race/scoping integration tests, and `tower::ServiceExt` HTTP state-machine & route-guard tests).
  * Production Vite + Tailwind v4 build outputs verified in `static/assets/`.
