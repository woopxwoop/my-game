import { canvas } from './canvas.ts';
import type { Source } from './source.ts';

/** Every source the board knows. SOURCES in .env picks which ones sync. */
export const allSources: readonly Source[] = [canvas];
