import test from 'node:test';
import assert from 'node:assert/strict';
import { renderMarkdownWithExcerpts } from './markdown.js';

test('escapes raw HTML and script injection in markdown body', () => {
  const input =
    'Hello <script>alert(1)</script> and <img src=x onerror=alert(2)>';
  const html = renderMarkdownWithExcerpts(input, []);
  assert.ok(!html.includes('<script>'));
  assert.ok(!html.includes('<img'));
  assert.ok(html.includes('&lt;script&gt;alert(1)&lt;/script&gt;'));
  assert.ok(html.includes('&lt;img src=x onerror=alert(2)&gt;'));
});

test('escapes quotes and HTML inside excerpt attributes', () => {
  const html = renderMarkdownWithExcerpts('Safe sample text here.', [
    { id: 'ex" onclick="alert(1)', quote: 'sample text' },
  ]);
  assert.ok(!html.includes('onclick="alert(1)"'));
  assert.ok(
    html.includes('data-woof-excerpt-anchor="ex&quot; onclick=&quot;alert(1)"'),
  );
});

test('highlights excerpts across emphasis and punctuation', () => {
  const md = 'Latency came in at **7.0 ms**. Vocalists tracked comfortably.';
  const html = renderMarkdownWithExcerpts(md, [
    {
      id: 'excerpt:vm-7ms',
      quote: 'came in at 7.0 ms. Vocalists tracked comfortably',
    },
  ]);
  assert.ok(
    html.includes(
      '<mark class="excerpt-mark" data-woof-excerpt-anchor="excerpt:vm-7ms"',
    ),
  );
  assert.ok(html.includes('<strong>7.0 ms</strong>.'));
});

test('marks the active excerpt with is-active class', () => {
  const html = renderMarkdownWithExcerpts(
    'Alpha beta gamma delta.',
    [{ id: 'excerpt:1', quote: 'beta gamma' }],
    'excerpt:1',
  );
  assert.ok(html.includes('class="excerpt-mark is-active"'));
});

test('highlights literal dollar signs, not HTML attributes', () => {
  const html = renderMarkdownWithExcerpts('A $& token.', [
    { id: 'dollars', quote: '$&' },
    { id: 'attribute', quote: 'excerpt-mark' },
  ]);
  assert.match(html, /data-woof-excerpt-anchor="dollars"[^>]*>\$&amp;<\/mark>/);
  assert.doesNotMatch(html, /data-woof-excerpt-anchor="attribute"/);
});

test('highlights every occurrence of a passage', () => {
  const html = renderMarkdownWithExcerpts('Some text. Some text.', [
    { id: 'repeated', quote: 'Some text' },
  ]);
  assert.equal(
    [...html.matchAll(/data-woof-excerpt-anchor="repeated"/g)].length,
    2,
  );
});

test('gives the active excerpt priority where passages overlap', () => {
  const html = renderMarkdownWithExcerpts(
    'Alpha beta gamma delta.',
    [
      { id: 'left', quote: 'Alpha beta gamma' },
      { id: 'right', quote: 'beta gamma delta' },
    ],
    'right',
  );
  assert.match(html, /data-woof-excerpt-anchor="left"[^>]*>Alpha <\/mark>/);
  assert.match(
    html,
    /data-woof-excerpt-anchor="right"[^>]*>beta gamma delta<\/mark>/,
  );
});

test('treats a bare hash as paragraph text', () => {
  assert.equal(renderMarkdownWithExcerpts('#hashtag'), '<p>#hashtag</p>');
});
