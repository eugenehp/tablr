// What the host can provide: `tablr serve` answers api/capabilities; a static
// deployment (GitHub Pages) ships capabilities.json; anything else means plain
// conversions only. Tables are never sent anywhere.
import { asset } from './paths.js';

export async function capabilities() {
  for (const path of ['api/capabilities', 'capabilities.json']) {
    try {
      const res = await fetch(asset(path), { cache: 'no-cache' });
      if (res.ok && (res.headers.get('content-type') ?? '').includes('json')) return await res.json();
    } catch {
      // try the next
    }
  }
  return { texlive: false, latex_in_browser: false };
}
