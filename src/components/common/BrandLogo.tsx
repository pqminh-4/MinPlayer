interface BrandLogoProps {
  size?: number;
  glow?: boolean;
  className?: string;
}

/**
 * MinPlayer unified 1:1 brand icon ("Obsidian Neo-M Ribbon"):
 * Displays the exact high-DPI master app icon matching the Windows Taskbar & Desktop
 * with an optional theme-reactive Aurora halo glow.
 */
export function BrandLogo({ size = 28, glow = false, className = '' }: BrandLogoProps) {
  return (
    <span
      className={`relative inline-flex shrink-0 items-center justify-center select-none ${className}`}
      style={{ width: size, height: size }}
    >
      {glow && (
        <span
          aria-hidden="true"
          className="pointer-events-none absolute -inset-1 rounded-full opacity-55 blur-md"
          style={{
            background:
              'radial-gradient(circle, rgba(var(--aurora-1) / 0.55), rgba(var(--aurora-3) / 0.35), transparent 72%)',
          }}
        />
      )}
      <img
        src="/app-icon.png"
        alt="MinPlayer"
        width={size}
        height={size}
        draggable={false}
        className="relative z-10 h-full w-full object-contain"
        style={
          glow
            ? { filter: 'drop-shadow(0 2px 10px rgba(var(--aurora-1) / 0.35))' }
            : undefined
        }
      />
    </span>
  );
}
