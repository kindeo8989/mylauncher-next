// 모드팩 소개에 쓰는 마크다운 바꾸기 시험: `node --test`
import test from 'node:test';
import assert from 'node:assert';
import { markdownToHtml } from '../src/lib/markdown.ts';

const flat = (s: string) => markdownToHtml(s).replace(/\n/g, '');

test('제목·굵게·기울임·링크·그림', () => {
  assert.strictEqual(flat('## 제목'), '<h2>제목</h2>');
  assert.strictEqual(flat('**굵게** 와 _기울임_'), '<p><strong>굵게</strong> 와 <em>기울임</em></p>');
  assert.strictEqual(flat('[글](https://modrinth.com/a)'), '<p><a href="https://modrinth.com/a">글</a></p>');
  assert.match(flat('![그림](https://cdn.modrinth.com/a.png)'), /<img src="https:\/\/cdn\.modrinth\.com\/a\.png" alt="그림">/);
});

test('목록: 안쪽 목록과, 점 목록 다음의 번호 목록', () => {
  assert.strictEqual(flat('- a\n  - b\n- c'), '<ul><li>a<ul><li>b</li></ul></li><li>c</li></ul>');
  assert.strictEqual(flat('- a\n\n1. x\n2. y'), '<ul><li>a</li></ul><ol><li>x</li><li>y</li></ol>');
});

test('코드는 글자 그대로, 표와 인용', () => {
  assert.strictEqual(flat('```\n<b>x</b>\n```'), '<pre>&lt;b&gt;x&lt;/b&gt;</pre>');
  assert.match(flat('|a|b|\n|---|---|\n|1|2|'), /<th>a<\/th>.*<td>2<\/td>/);
  assert.strictEqual(flat('> 글'), '<blockquote><p>글</p></blockquote>');
});

test('주소를 글 끝에 모아 적은 링크', () => {
  assert.strictEqual(flat('[글][1] 과 [이름][]\n\n[1]: https://modrinth.com/a\n[이름]: https://modrinth.com/b "설명"'), '<p><a href="https://modrinth.com/a">글</a> 과 <a href="https://modrinth.com/b">이름</a></p>');
  assert.strictEqual(flat('[글][9]'), '<p>[글][9]</p>');
});

test('인용은 8겹까지만 겹치고, >가 아주 많아도 오류가 나지 않는다', () => {
  const depth = (s: string) => flat(s).split('<blockquote>').length - 1;
  assert.strictEqual(flat('> > 글'), '<blockquote><blockquote><p>글</p></blockquote></blockquote>');
  assert.strictEqual(depth(`${'> '.repeat(8)}글`), 8);
  for (const n of [9, 20_000, 200_000]) {
    assert.strictEqual(depth(`${'>'.repeat(n)}글`), 8);
    assert.match(flat(`${'> '.repeat(n)}글`), /<p>글<\/p>/);
  }
});

test('악의적인 글이 결과를 수백 배로 부풀리지 못한다 (NUL 자리표시·주소 모아 적기)', () => {
  const t0 = Date.now();
  // 1) NUL로 자리표시를 꾸며 서로 가리키게 한다
  const forged = `\`${'\u00000\u0000'.repeat(500)}\` \`\`x\`\` ${'\u00000\u0000 \u00001\u0000 '.repeat(500)}`;
  const a = markdownToHtml(forged);
  assert.ok(a.length < forged.length * 4, `NUL: ${forged.length} → ${a.length}`);
  assert.ok(!a.includes('\u0000'));
  // 2) 긴 주소 하나를 [a][r]로 수없이 쓴다
  const refSrc = `${'[a][r] '.repeat(2000)}\n\n[r]: https://x.com/${'a'.repeat(1900)}`;
  const b = markdownToHtml(refSrc);
  assert.ok(b.length < refSrc.length * 4, `ref: ${refSrc.length} → ${b.length}`);
  const c = markdownToHtml(`[a][r]\n\n[r]: https://x.com/${'a'.repeat(5000)}`);
  assert.ok(c.includes('[a][r]') && c.length < 20_000, '너무 긴 주소는 펼치지 않는다');
  // 3) 아주 긴 글은 잘린다
  assert.ok(markdownToHtml('a '.repeat(2_000_000)).length < 1_100_000);
  assert.ok(Date.now() - t0 < 3000);
});

test('보통 글은 그대로 그려진다 (자리표시·주소 모아 적기)', () => {
  assert.strictEqual(flat('`a` \\* **b**'), '<p><code>a</code> * <strong>b</strong></p>');
  assert.strictEqual(flat('[글][r] [글][r]\n\n[r]: https://modrinth.com/a'), '<p><a href="https://modrinth.com/a">글</a> <a href="https://modrinth.com/a">글</a></p>');
});
