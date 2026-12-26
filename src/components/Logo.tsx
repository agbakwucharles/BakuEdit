/** The mark of BakuEdit: a B made of two clips, cut by the playhead */
export const Logo = ({ className }: { className?: string }) => (
  <svg viewBox="0 0 64 64" className={className} aria-hidden>
    <rect x="1" y="1" width="62" height="62" rx="14" fill="#111114" stroke="#2c2c32" strokeWidth="2" />
    <path d="M18 14H35a9 9 0 0 1 0 18H18Z" fill="#f2f2f4" />
    <path d="M18 34H39a8 8 0 0 1 0 16H18Z" fill="#f2f2f4" opacity=".62" />
    <path d="M28 9V55" stroke="#111114" strokeWidth="7" />
    <path d="M28 10V54" stroke="#ef2f2f" strokeWidth="3" strokeLinecap="round" />
    <path d="M23.5 7h9l-4.5 6.5Z" fill="#ef2f2f" stroke="#ef2f2f" strokeLinejoin="round" />
  </svg>
);
