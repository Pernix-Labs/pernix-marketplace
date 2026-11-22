/** The Pernix "P" mark from design logo(); the box (size, fill, radius) comes from the caller's class. */
export function LogoMark({ class: cls }: { class: string }) {
  return (
    <span class={cls}>
      <svg viewBox="0 0 24 24" width="24" height="24" aria-hidden="true">
        <path
          d="M8 17 L8 7 L13 7 A3 3 0 0 1 13 13 L8 13"
          fill="none"
          stroke="currentColor"
          stroke-width="2"
          stroke-linecap="round"
          stroke-linejoin="round"
        />
      </svg>
    </span>
  );
}
