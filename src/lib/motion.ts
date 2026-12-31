import { cubicOut } from 'svelte/easing';
import type { TransitionConfig } from 'svelte/transition';

// Transition của Svelte chạy bằng Web Animations nên phải tự tôn trọng Reduce Motion
const reduced =
  typeof matchMedia !== 'undefined' && matchMedia('(prefers-reduced-motion: reduce)').matches;

export const dur = (ms: number) => (reduced ? 0 : ms);

/** Nhánh xương mọc ra từ trục: scaleX quanh gốc, giữ nguyên góc xoay. */
export function grow(_node: Element, { rot, enabled }: { rot: number; enabled: boolean }): TransitionConfig {
  if (!enabled || reduced) return { duration: 0 };
  return { duration: 160, easing: cubicOut, css: (t) => `transform: rotate(${rot}deg) scaleX(${t})` };
}

/** Nhãn hiện sau khi nhánh mọc xong. */
export function rise(_node: Element, { enabled }: { enabled: boolean }): TransitionConfig {
  if (!enabled || reduced) return { duration: 0 };
  return {
    delay: 80,
    duration: 160,
    easing: cubicOut,
    css: (t) => `opacity: ${t}; transform: translateX(${(1 - t) * -6}px)`,
  };
}
