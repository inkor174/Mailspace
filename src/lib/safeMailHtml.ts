import DOMPurify from 'dompurify';

export type MailLink = { url: string; host: string };

export function prepareMailHtml(html: string): { html: string; links: MailLink[] } {
  if (html.length > 2_000_000) return { html: '<p>This HTML message is too large to display safely.</p>', links: [] };
  const clean = DOMPurify.sanitize(html, {
    USE_PROFILES: { html: true },
    FORBID_TAGS: ['img', 'video', 'audio', 'iframe', 'form', 'script', 'svg', 'object', 'embed', 'style', 'link', 'meta', 'base'],
    FORBID_ATTR: ['srcset', 'style', 'background', 'src'],
  });
  const document = new DOMParser().parseFromString(clean, 'text/html');
  const links: MailLink[] = [];
  document.querySelectorAll('a').forEach(anchor => {
    const address = anchor.getAttribute('href');
    anchor.removeAttribute('href');
    if (!address) return;
    try {
      const url = new URL(address);
      if (!['http:', 'https:'].includes(url.protocol) || url.username || url.password || !url.hostname) return;
      if (links.length < 30) links.push({ url: url.href, host: url.hostname });
      anchor.append(` [${url.hostname}]`);
    } catch { /* Relative or malformed links have no trusted destination. */ }
  });
  return { html: document.body.innerHTML, links };
}
