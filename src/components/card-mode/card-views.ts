import { findTab, twinView } from "@/lib/tab-text";
import { sharesFileWith, type Tab } from "@/stores/app-store";
import type { CardDocument, CardSettings, SlideData } from "./types";

/** The cards as a view shows them. */
export interface Deck extends CardDocument {
  /** The cards before each change of their number or order. */
  history: SlideData[][];
}

export interface CardView {
  tabId: string;
  deck: () => Deck;
  /** Shows the cards of another view of the same file. */
  show: (deck: Deck) => void;
  /** Whether it has edits that no save has taken yet. */
  isPending: () => boolean;
}

const views = new Set<CardView>();

export function registerCardView(view: CardView): () => void {
  views.add(view);
  return () => void views.delete(view);
}

/** The view of another tab with the cards of tab `tabId`, if one is on screen: what is changed in one is in both. */
export function cardTwin(tabId: string): CardView | null {
  return twinView(views, tabId);
}

/** Whether a view of the cards of `tab` has edits that no save has taken yet. */
export function hasPendingEdits(tab: Tab): boolean {
  return [...views].some((view) => {
    const shown = view.isPending() && findTab(view.tabId);
    return shown && sharesFileWith(shown, tab);
  });
}

/** Whether a view shows its cards with these very settings. */
export function isLookShown(settings: CardSettings): boolean {
  return [...views].some((view) => view.deck().settings === settings);
}
