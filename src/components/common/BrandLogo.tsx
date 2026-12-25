interface BrandLogoProps {
  size?: number;
  glow?: boolean;
  className?: string;
}

/**
 * MinPlayer official MinLogo v2.0 mark — clean, crisp, zero neon halo.
 */
export function BrandLogo({ size = 24, className = '' }: BrandLogoProps) {
  return (
    <span
      className={`relative inline-flex shrink-0 items-center justify-center select-none ${className}`}
      style={{ width: size, height: size }}
    >
      <img
        src="/app-icon.png"
        alt="MinPlayer"
        width={size}
        height={size}
        draggable={false}
        className="h-full w-full rounded-[22%] object-contain"
      />
    </span>
  );
}
