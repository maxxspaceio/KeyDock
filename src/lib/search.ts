import { CATEGORY_LABELS, type AppView } from "../types";

interface SearchField {
  raw: string;
  fullPinyin: string;
  initials: string;
}

export interface SearchDocument {
  source: string;
  fields: SearchField[];
}

/** raw 表示直接命中原文，pinyin 表示经由拼音或首字母命中。 */
export type MatchKind = "raw" | "pinyin";

export interface AppMatch {
  score: number;
  kind: MatchKind;
}

let pinyinModule: Promise<typeof import("pinyin-pro")> | null = null;
const documentCache = new Map<string, SearchDocument>();

function fieldsFor(app: AppView): string[] {
  return [
    app.name,
    app.description,
    app.exePath,
    CATEGORY_LABELS[app.category] ?? app.category,
  ];
}

function sourceFor(fields: string[]): string {
  return fields.join("\0");
}

async function buildDocument(app: AppView): Promise<SearchDocument> {
  const fields = fieldsFor(app);
  const source = sourceFor(fields);
  const cached = documentCache.get(app.id);
  if (cached?.source === source) return cached;

  pinyinModule ??= import("pinyin-pro");
  const { pinyin } = await pinyinModule;
  const options = { toneType: "none", separator: "", nonZh: "consecutive" } as const;
  const document: SearchDocument = {
    source,
    fields: fields.map((field) => ({
      raw: field.toLowerCase(),
      fullPinyin: pinyin(field, options).toLowerCase(),
      initials: pinyin(field, { ...options, pattern: "first" }).toLowerCase(),
    })),
  };
  documentCache.set(app.id, document);
  return document;
}

export async function buildSearchIndex(apps: AppView[]): Promise<Map<string, SearchDocument>> {
  const documents = await Promise.all(apps.map(buildDocument));
  const ids = new Set(apps.map((app) => app.id));
  for (const id of documentCache.keys()) {
    if (!ids.has(id)) documentCache.delete(id);
  }
  return new Map(apps.map((app, index) => [app.id, documents[index]]));
}

function isSubsequence(keyword: string, value: string): boolean {
  let index = 0;
  for (const char of value) {
    if (char === keyword[index]) index += 1;
    if (index === keyword.length) return true;
  }
  return false;
}

function scoreField(field: SearchField, keyword: string, isName: boolean): AppMatch | null {
  if (field.raw === keyword) return { score: isName ? 120 : 80, kind: "raw" };
  if (field.raw.startsWith(keyword)) return { score: isName ? 110 : 65, kind: "raw" };
  if (field.raw.includes(keyword)) return { score: isName ? 100 : 55, kind: "raw" };
  if (field.fullPinyin.startsWith(keyword)) return { score: isName ? 95 : 50, kind: "pinyin" };
  if (field.initials.startsWith(keyword)) return { score: isName ? 90 : 45, kind: "pinyin" };
  // 子序列兜底只作用于名称：描述和路径里零散出现的字母会导致明显的误匹配。
  if (!isName) return null;
  if (isSubsequence(keyword, field.raw)) return { score: 70, kind: "raw" };
  if (isSubsequence(keyword, field.fullPinyin)) return { score: 65, kind: "pinyin" };
  if (isSubsequence(keyword, field.initials)) return { score: 60, kind: "pinyin" };
  return null;
}

/** 返回最佳匹配及命中方式；未命中返回 null。 */
export function matchApp(
  app: AppView,
  document: SearchDocument | undefined,
  query: string,
): AppMatch | null {
  const keyword = query.trim().toLowerCase();
  if (!keyword) return { score: 0, kind: "raw" };

  const rawFields = fieldsFor(app);
  const currentSource = sourceFor(rawFields);
  const fields =
    document?.source === currentSource
      ? document.fields
      : rawFields.map((raw) => ({ raw: raw.toLowerCase(), fullPinyin: "", initials: "" }));

  let best: AppMatch | null = null;
  fields.forEach((field, index) => {
    const match = scoreField(field, keyword, index === 0);
    if (match !== null && (best === null || match.score > best.score)) best = match;
  });
  return best;
}

export function scoreApp(
  app: AppView,
  document: SearchDocument | undefined,
  query: string,
): number | null {
  return matchApp(app, document, query)?.score ?? null;
}
