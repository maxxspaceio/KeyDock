---
name: "KeyDock"
description: "A restrained, native-feeling Windows floating command launcher design system with pure neutral graphite-gray surfaces and a single cobalt-blue primary accent."
---

## Overview

KeyDock is a lightweight, keyboard-driven Windows desktop application launcher built for indie developers and power users to unify their self-developed tools into a single centered floating command palette. The interface feels calm, engineered, and immediate—combining **Minimalism** with **Neutral Tonal Layering** so the launcher reads as a native Windows 11 utility rather than a colorful dashboard. Light mode uses crisp, untinted neutral grays and a single restrained cobalt-blue accent for primary focus and launch actions.

## Colors

The palette is intentionally monochromatic and restrained: pure neutral grays (`#F3F4F6` to `#18181B`) form 95% of the interface, paired with a single **Cobalt Blue** primary (`#1D4ED8` / `#0037B0`) for active selection, launch actions, and progress bars. Uninstalled apps and secondary controls use neutral slate tones instead of competing accent hues, keeping status dots (`success`, `warning`, `error`) small and purposeful.

- **Primary:** Active card focus ring, selected filter pill, primary launch/save actions, and install progress bar.
- **Secondary:** Neutral slate for secondary actions and uninstalled app indicators so multiple hues never compete on screen.
- **Semantic Status:** Used strictly for tiny status dots and dependency check indicators (`success`, `warning`, `error`).

```yaml
colors:
  accent: "#1D4ED8"
  success: "#16A34A"
  on-success: "#272727"
  success-container: "#F0FDF4"
  on-success-container: "#166534"
  warning: "#D97706"
  on-warning: "#2A2A2A"
  warning-container: "#FFFBEB"
  on-warning-container: "#92400E"
  light:
    primary: "#1D4ED8"
    on-primary: "#FFFFFF"
    primary-container: "#1E40AF"
    on-primary-container: "#DBEAFE"
    secondary: "#334155"
    on-secondary: "#FFFFFF"
    secondary-container: "#F1F5F9"
    on-secondary-container: "#1E293B"
    tertiary: "#475569"
    on-tertiary: "#FFFFFF"
    tertiary-container: "#F8FAFC"
    on-tertiary-container: "#334155"
    error: "#DC2626"
    on-error: "#FFFFFF"
    error-container: "#FEF2F2"
    on-error-container: "#991B1B"
    background: "#EFF1F5"
    on-background: "#18181B"
    surface: "#F8F9FB"
    surface-dim: "#E4E6EB"
    surface-bright: "#FFFFFF"
    surface-container-lowest: "#FFFFFF"
    surface-container-low: "#F3F4F6"
    surface-container: "#ECEEF2"
    surface-container-high: "#E5E7EB"
    surface-container-highest: "#D8DCE3"
    on-surface: "#18181B"
    surface-variant: "#E5E7EB"
    on-surface-variant: "#4B5563"
    outline: "#6B7280"
    outline-variant: "#D1D5DB"
    inverse-surface: "#18181B"
    inverse-on-surface: "#F4F4F5"
    inverse-primary: "#93C5FD"
  dark:
    primary: "#93C5FD"
    on-primary: "#1E3A8A"
    primary-container: "#1D4ED8"
    on-primary-container: "#DBEAFE"
    secondary: "#CBD5E1"
    on-secondary: "#0F172A"
    secondary-container: "#334155"
    on-secondary-container: "#F1F5F9"
    tertiary: "#94A3B8"
    on-tertiary: "#0F172A"
    tertiary-container: "#1E293B"
    on-tertiary-container: "#E2E8F0"
    error: "#FCA5A5"
    on-error: "#7F1D1D"
    error-container: "#991B1B"
    on-error-container: "#FEE2E2"
    background: "#111317"
    on-background: "#F4F4F5"
    surface: "#111317"
    surface-dim: "#111317"
    surface-bright: "#27272A"
    surface-container-lowest: "#09090B"
    surface-container-low: "#18181B"
    surface-container: "#1F2026"
    surface-container-high: "#27272A"
    surface-container-highest: "#3F3F46"
    on-surface: "#F4F4F5"
    surface-variant: "#27272A"
    on-surface-variant: "#A1A1AA"
    outline: "#71717A"
    outline-variant: "#27272A"
    inverse-surface: "#F4F4F5"
    inverse-on-surface: "#18181B"
    inverse-primary: "#1D4ED8"
```

## Typography

LaunchDock uses a three-role Google Fonts system: **Plus Jakarta Sans** for crisp geometric headings and app titles, **Noto Sans SC** for clean Simplified Chinese UI labels and descriptions, and **Source Code Pro** for executable paths, version numbers, config keys, and keyboard shortcut caps. Scale follows a tight 1.25 ratio suited to compact desktop utility panels.

```yaml
typography:
  display-md:
    fontFamily: "Plus Jakarta Sans"
    fontSize: 36px
    fontWeight: 700
    lineHeight: 42px
    letterSpacing: -0.5px
  display-md-mobile:
    fontFamily: "Plus Jakarta Sans"
    fontSize: 28px
    fontWeight: 700
    lineHeight: 34px
    letterSpacing: -0.25px
  headline-lg:
    fontFamily: "Plus Jakarta Sans"
    fontSize: 24px
    fontWeight: 700
    lineHeight: 30px
    letterSpacing: -0.25px
  headline-md:
    fontFamily: "Plus Jakarta Sans"
    fontSize: 18px
    fontWeight: 600
    lineHeight: 24px
    letterSpacing: -0.1px
  title-md:
    fontFamily: "Noto Sans SC"
    fontSize: 15px
    fontWeight: 600
    lineHeight: 22px
    letterSpacing: 0px
  body-md:
    fontFamily: "Noto Sans SC"
    fontSize: 13px
    fontWeight: 400
    lineHeight: 20px
    letterSpacing: 0px
  body-sm:
    fontFamily: "Noto Sans SC"
    fontSize: 12px
    fontWeight: 400
    lineHeight: 18px
    letterSpacing: 0px
  label-lg:
    fontFamily: "Noto Sans SC"
    fontSize: 13px
    fontWeight: 600
    lineHeight: 18px
    letterSpacing: 0.1px
  label-sm:
    fontFamily: "Noto Sans SC"
    fontSize: 11px
    fontWeight: 500
    lineHeight: 16px
    letterSpacing: 0.2px
  mono-md:
    fontFamily: "Source Code Pro"
    fontSize: 12px
    fontWeight: 500
    lineHeight: 18px
    letterSpacing: 0px
  mono-sm:
    fontFamily: "Source Code Pro"
    fontSize: 11px
    fontWeight: 500
    lineHeight: 14px
    letterSpacing: 0px
```

## Layout & Spacing

The launcher is framed as a centered floating overlay (`max-w-[820px]`) hovering over a clean desktop backdrop, keeping focus strictly on the command surface. Inside the panel, layout uses a 12-column CSS Grid or 3-column app tile grid with a strict 4px base unit (`12px` compact card padding, `12px` grid gaps, `16px`–`20px` outer panel padding) to maximize scannability without visual clutter.

```yaml
spacing:
  gutter-xs: 4px
  gutter-sm: 8px
  gutter-md: 12px
  gutter-lg: 16px
  gutter-xl: 20px
  section: 24px
  page-margin: 32px
```

## Elevation & Depth

Hierarchy relies on **Tonal Layers** paired with a subtle ambient drop shadow on the floating command panel itself. The outer floating window uses `surface` (`#F7FAF8`) with a soft `1px` `outline-variant` hairline and diffused shadow (`0 24px 60px -12px rgba(24, 28, 28, 0.16)`), while inner app tiles step up cleanly to `surface-container-lowest` (`#FFFFFF`) or `surface-container-low` (`#F1F4F3`) without heavy drop shadows or neon glows.

## Shapes

The outer floating panel uses a soft `16px` (`lg`) corner radius, inner app cards and config rows step down to `10px` (`md`), and interactive buttons, search inputs, and keyboard shortcut keycaps use `8px` (`DEFAULT`) or `6px` (`sm`). Filter chips and status pills use `9999px` (`full`).

```yaml
rounded:
  sm: 6px
  DEFAULT: 8px
  md: 10px
  lg: 16px
  xl: 20px
  full: 9999px
```

## Motion & Micro-interaction

Motion is crisp and mechanical, tuned for a keyboard-first launcher. Focus highlights and hover transitions land in `100ms` so arrow-key navigation feels instantaneous; panel summon and modal transitions take `180ms` with a fast-out decelerating curve. Progress bars animate smoothly without decorative looping pulses.

```yaml
motion:
  state-change:
    duration: 100ms
    delay: 0ms
    timingFunction: ease-out
  surface-enter:
    duration: 180ms
    delay: 0ms
    timingFunction: cubic-bezier(0.2, 0, 0, 1)
  surface-exit:
    duration: 120ms
    delay: 0ms
    timingFunction: cubic-bezier(0.3, 0, 1, 1)
```

## Voice & Content Strategy

Copy is written in concise, direct Simplified Chinese with technical identifiers (version numbers, executable paths, `Ctrl+Space` shortcuts) rendered in monospace. Action labels always use clear verb-object phrases such as **启动应用**, **立即安装**, **保存配置**, or **重新检测**, avoiding vague labels like "确定" or "提交". Empty and error states state the exact config or runtime issue and provide a direct recovery action.

## Components

Component implementations live as individual HTML sticker sheet files in
`components/`. Each file contains the canonical, styled HTML components with
`<!-- COMPONENT: name -->` comment markers. Read each file before use.

- **Badge** → `@components/badge.html` — `badge-numeric`, `badge-dot`
- **Button** → `@components/button.html` — `button-primary`, `button-icon`, `button-with-icon`
- **Card** → `@components/card.html` — `card-elevated`, `card-action`, `card-interactive`, `card-interactive-2`
- **Chip** → `@components/chip.html` — `chip-action`, `chip-input`, `chip-with-icon`
- **Searchbar** → `@components/searchbar.html` — `searchbar-standard`, `searchbar-with-suggestions`
