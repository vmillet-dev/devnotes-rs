import { NAME, REPOSITORY, SITE, SLUG } from './generated/names';

export { NAME, REPOSITORY, SLUG };

/** The site's host, as a sentence names it. */
export const HOST = new URL(SITE).host;

export const CHANGELOG = `${REPOSITORY}/blob/main/CHANGELOG.md`;

export const LICENSE = `${REPOSITORY}/blob/main/LICENSE`;

/** An absolute address on this site, for the canonical link and the social cards. */
export function absolute(path: string): string {
  return new URL(path, SITE).toString();
}
