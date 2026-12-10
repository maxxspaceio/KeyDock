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

function scoreField(field: SearchField, keyword: string, isName: boolean): number | null {
  if (field.raw === keyword) return isName ? 120 : 80;
  if (field.raw.startsWith(keyword)) return isName ? 110 : 65;
  if (field.raw.includes(keyword)) return isName ? 100 : 55;
  if (field.fullPinyin.startsWith(keyword)) return isName ? 95 : 50;
  if (field.initials.startsWith(keyword)) return isName ? 90 : 45;
  if (isSubsequence(keyword, field.raw)) return isName ? 70 : 35;
  if (isSubsequence(keyword, field.fullPinyin)) return isName ? 65 : 30;
  if (isSubsequence(keyword, field.initials)) return isName ? 60 : 25;
  return null;
}

export function scoreApp(
  app: AppView,
  document: SearchDocument | undefined,
  query: string,
): number | null {
  const keyword = query.trim().toLowerCase();
  if (!keyword) return 0;

  const rawFields = fieldsFor(app);
  const currentSource = sourceFor(rawFields);
  const fields =
    document?.source === currentSource
      ? document.fields
      : rawFields.map((raw) => ({ raw: raw.toLowerCase(), fullPinyin: "", initials: "" }));

  let best: number | null = null;
  fields.forEach((field, index) => {
    const score = scoreField(field, keyword, index === 0);
    if (score !== null && (best === null || score > best)) best = score;
  });
  return best;
}
