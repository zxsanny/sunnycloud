import { HighlightStyle, syntaxHighlighting } from '@codemirror/language';
import type { Extension } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { tags as t } from '@lezer/highlight';

// Everything in the colours of tokens.css, which hold for the light and the dark theme.
const control = {
  backgroundColor: 'var(--btn-secondary-bg)',
  backgroundImage: 'none',
  border: '1px solid var(--btn-secondary-border)',
  borderRadius: 'var(--radius-sm)',
  color: 'var(--text-primary)',
  font: '500 13px var(--font-ui)',
  padding: '3px 8px',
};

const person = (index: number, colour: string) => ({
  [`.cm-person-${index}`]: { borderColor: colour },
  [`.cm-person-${index} .cm-person-name`]: { backgroundColor: colour },
  [`.cm-picked-${index}`]: { backgroundColor: `color-mix(in srgb, ${colour} 28%, transparent)` },
});

const look = EditorView.theme({
  '&': { height: '100%', fontSize: '13px', color: 'var(--text-primary)' },
  '&.cm-focused': { outline: 'none' },
  '.cm-scroller': { fontFamily: 'var(--font-mono)', lineHeight: '1.6' },
  '.cm-content': { caretColor: 'var(--text-primary)', padding: '10px 0' },
  '.cm-cursor': { borderLeftColor: 'var(--text-primary)', borderLeftWidth: '2px' },
  '.cm-gutters': {
    backgroundColor: 'transparent',
    color: 'var(--text-tertiary)',
    border: 'none',
    paddingLeft: '6px',
  },
  '.cm-activeLine': { backgroundColor: 'var(--bg-hover)' },
  '.cm-activeLineGutter': { backgroundColor: 'transparent', color: 'var(--text-primary)' },
  '&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground':
    { backgroundColor: 'var(--action-subtle)' },
  '.cm-matchingBracket, &.cm-focused .cm-matchingBracket': {
    backgroundColor: 'var(--action-subtle)',
    outline: '1px solid var(--border-strong)',
  },
  '.cm-searchMatch': { backgroundColor: 'color-mix(in srgb, var(--sun) 35%, transparent)' },
  '.cm-searchMatch-selected': {
    backgroundColor: 'color-mix(in srgb, var(--sun) 70%, transparent)',
  },
  '.cm-panels': { backgroundColor: 'var(--bg-raised)', color: 'var(--text-primary)' },
  '.cm-panels-top': { borderBottom: '1px solid var(--border)' },
  '.cm-panel.cm-search': { padding: '8px 36px 8px 10px', font: '500 13px var(--font-ui)' },
  '.cm-panel.cm-search input, .cm-panel.cm-search button, .cm-panel.cm-search label': {
    margin: '3px 6px 3px 0',
    fontSize: '13px',
  },
  '.cm-textfield': control,
  '.cm-button': { ...control, cursor: 'pointer' },
  '.cm-button:active': { backgroundImage: 'none', backgroundColor: 'var(--bg-hover)' },
  '.cm-textfield:focus-visible, .cm-button:focus-visible': {
    outline: '2px solid var(--focus-ring)',
    outlineOffset: '1px',
  },
  '.cm-panel.cm-search [name=close]': {
    color: 'var(--text-secondary)',
    fontSize: '18px',
    right: '10px',
  },
  '.cm-person': {
    position: 'relative',
    borderLeft: '2px solid',
    marginLeft: '-1px',
    marginRight: '-1px',
  },
  '.cm-person-name': {
    position: 'absolute',
    left: '-2px',
    bottom: '100%',
    padding: '0 5px',
    borderRadius: '4px 4px 4px 0',
    color: 'var(--on-action)',
    font: '600 11px/16px var(--font-ui)',
    whiteSpace: 'nowrap',
    pointerEvents: 'none',
    zIndex: '1',
  },
  // On the first line there is no room above.
  '.cm-line:first-child .cm-person-name': {
    bottom: 'auto',
    top: '100%',
    borderRadius: '0 4px 4px 4px',
  },
  ...person(0, 'var(--action)'),
  ...person(1, 'var(--success)'),
  ...person(2, 'var(--warning)'),
  ...person(3, 'var(--danger)'),
  ...person(4, 'var(--text-secondary)'),
  ...person(5, 'var(--action-active)'),
});

const colours = HighlightStyle.define([
  {
    tag: [t.keyword, t.modifier, t.operatorKeyword, t.controlKeyword],
    color: 'var(--link)',
    fontWeight: '600',
  },
  { tag: [t.string, t.special(t.string), t.regexp, t.inserted], color: 'var(--success)' },
  { tag: [t.number, t.bool, t.null, t.atom, t.unit, t.deleted], color: 'var(--danger)' },
  {
    tag: [t.comment, t.meta, t.processingInstruction],
    color: 'var(--text-tertiary)',
    fontStyle: 'italic',
  },
  { tag: [t.tagName, t.className, t.typeName, t.namespace, t.labelName], color: 'var(--warning)' },
  {
    tag: [t.attributeName, t.propertyName, t.special(t.variableName)],
    color: 'var(--on-action-subtle)',
  },
  {
    tag: [t.function(t.variableName), t.function(t.propertyName)],
    color: 'var(--on-action-subtle)',
    fontWeight: '600',
  },
  { tag: t.heading, color: 'var(--text-primary)', fontWeight: '700' },
  { tag: t.strong, fontWeight: '700' },
  { tag: t.emphasis, fontStyle: 'italic' },
  { tag: t.strikethrough, textDecoration: 'line-through' },
  { tag: [t.link, t.url], color: 'var(--link)', textDecoration: 'underline' },
  { tag: t.invalid, color: 'var(--danger)', textDecoration: 'underline wavy' },
]);

export const theme: Extension = [look, syntaxHighlighting(colours)];
