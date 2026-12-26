/**
 * Word Frequency Analysis for prose auditing.
 *
 * Extracts plain text from TipTap editor, tokenizes, filters stop-words,
 * and returns frequency data sorted by count descending.
 */

// ── Types ─────────────────────────────────────────────────

export interface WordFrequencyEntry {
  word: string;
  count: number;
  /** Percentage of total (non-stop) words */
  percent: number;
}

export interface WordFrequencyResult {
  entries: WordFrequencyEntry[];
  /** Total words analyzed (after stop-word removal) */
  totalAnalyzed: number;
  /** Total words in the document (before stop-word removal) */
  totalWords: number;
  /** Unique words count */
  uniqueWords: number;
}

// ── Stop-word lists ───────────────────────────────────────

const STOP_WORDS_IT = new Set([
  // Articles
  "il", "lo", "la", "i", "gli", "le", "l", "un", "uno", "una",
  // Prepositions
  "di", "a", "da", "in", "con", "su", "per", "tra", "fra",
  // Articulated prepositions
  "al", "allo", "alla", "ai", "agli", "alle",
  "del", "dello", "della", "dei", "degli", "delle",
  "dal", "dallo", "dalla", "dai", "dagli", "dalle",
  "nel", "nello", "nella", "nei", "negli", "nelle",
  "sul", "sullo", "sulla", "sui", "sugli", "sulle",
  // Before an apostrophe
  "all", "dell", "dall", "nell", "sull", "quell", "quest", "anch", "com", "po",
  // Conjunctions
  "e", "o", "ma", "però", "anche", "né", "che", "se", "come", "quando",
  "perché", "poiché", "mentre", "quindi", "dunque", "oppure",
  // Pronouns
  "io", "tu", "lui", "lei", "noi", "voi", "loro", "esso", "essa",
  "mi", "ti", "ci", "vi", "si", "me", "te", "ce", "ve", "se",
  "questo", "questa", "questi", "queste", "quello", "quella", "quelli", "quelle",
  "chi", "cui", "quale", "quali",
  // Common verbs (auxiliary/copular)
  "è", "sono", "era", "erano", "sei", "siamo", "siete", "stato", "stata",
  "ha", "ho", "hai", "hanno", "abbiamo", "avete", "aveva", "avevano",
  "essere", "avere", "fare", "dire", "andare", "stare",
  "fatto", "detto", "andato", "stata", "stati", "state",
  // Adverbs / function words
  "non", "più", "molto", "poco", "già", "ancora", "sempre", "mai", "solo",
  "così", "dove", "qui", "là", "ora", "poi", "dopo", "prima",
  "tutto", "tutti", "tutta", "tutte", "ogni", "altro", "altra", "altri", "altre",
  "proprio", "stesso", "stessa",
  // Misc
  "c", "d", "s", "n",
]);

const STOP_WORDS_EN = new Set([
  // Articles
  "a", "an", "the",
  // Prepositions
  "at", "by", "for", "from", "in", "into", "of", "on", "to", "with",
  // Conjunctions
  "and", "but", "or", "nor", "so", "yet", "both", "either", "neither",
  "if", "when", "while", "because", "since", "although", "though",
  // Pronouns
  "i", "me", "my", "mine", "myself",
  "you", "your", "yours", "yourself",
  "he", "him", "his", "himself",
  "she", "her", "hers", "herself",
  "it", "its", "itself",
  "we", "us", "our", "ours", "ourselves",
  "they", "them", "their", "theirs", "themselves",
  "this", "that", "these", "those",
  "who", "whom", "whose", "which", "what",
  // Common verbs
  "is", "am", "are", "was", "were", "be", "been", "being",
  "has", "have", "had", "having",
  "do", "does", "did", "doing", "done",
  "will", "would", "shall", "should", "may", "might", "can", "could",
  "must", "need",
  // Adverbs / function words
  "not", "no", "very", "just", "also", "still", "even", "only",
  "here", "there", "now", "then", "where", "how", "why",
  "all", "each", "every", "any", "some", "few", "many", "much",
  "more", "most", "other", "another", "such",
  "than", "too", "as", "about", "up", "out", "down",
  // Contractions fragments
  "s", "t", "re", "ve", "ll", "d", "m",
]);

const ALL_STOP_WORDS = new Set([...STOP_WORDS_IT, ...STOP_WORDS_EN]);

// ── Analysis ──────────────────────────────────────────────

/**
 * Extract plain text from a TipTap editor instance.
 * Uses the editor's document to get clean text without HTML tags.
 */
export function extractPlainText(editor: {
  state: { doc: { content: { size: number }; textBetween: (from: number, to: number, block: string, leaf: string) => string } };
}): string {
  // Blocks and line breaks are apart: the last word of a paragraph is not one with the first of the next.
  const { doc } = editor.state;
  return doc.textBetween(0, doc.content.size, "\n", " ");
}

/**
 * Tokenize text into lowercase words. Punctuation separates them, apostrophes
 * included («c'era» is «c» and «era»), except inside a number.
 */
function tokenize(text: string): string[] {
  const clean = text
    .toLowerCase()
    // Soft hyphens and the like are inside a word, and are not seen
    .replace(/\p{Cf}/gu, "")
    // «don't» is one word, and says «not»
    .replace(/\p{L}+n['\u2019]t(?!\p{L})/gu, "not");
  const words = clean.match(/\p{N}+(?:[.,]\p{N}+)+|[\p{L}\p{M}\p{N}]+/gu) ?? [];
  return words.filter((w) => w.length > 1); // skip single chars
}

/**
 * Analyze word frequency in text.
 *
 * Stop-words for all supported languages (IT + EN) are always filtered,
 * so the analysis works regardless of the document language.
 *
 * @param text Plain text to analyze
 * @param _lang Unused (kept for API compat) — all stop-word lists are merged
 * @param minLength Minimum word length to include (default: 2)
 * @returns Sorted frequency analysis
 */
export function analyzeWordFrequency(
  text: string,
  _lang: string = "it",
  minLength: number = 2,
): WordFrequencyResult {
  const words = tokenize(text);
  const totalWords = words.length;

  // Count frequencies, excluding stop-words from ALL languages
  const counts = new Map<string, number>();
  for (const word of words) {
    if (word.length < minLength) continue;
    if (ALL_STOP_WORDS.has(word)) continue;
    counts.set(word, (counts.get(word) ?? 0) + 1);
  }

  const totalAnalyzed = Array.from(counts.values()).reduce((sum, c) => sum + c, 0);

  const entries: WordFrequencyEntry[] = Array.from(counts.entries())
    .map(([word, count]) => ({
      word,
      count,
      percent: totalAnalyzed > 0 ? (count / totalAnalyzed) * 100 : 0,
    }))
    .sort((a, b) => b.count - a.count);

  return {
    entries,
    totalAnalyzed,
    totalWords,
    uniqueWords: counts.size,
  };
}
