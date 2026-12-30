import { useRuntimeContextStore } from "@/features/settings/useRuntimeContextStore";
import { OpenLokaLogo } from "./OpenLokaLogo";

interface BrandLogoProps {
  className?: string;
}

/**
 * Renders the official `<OpenLokaLogo />` by default, or safely renders an OEM white-label
 * SVG icon via an isolated `data:image/svg+xml` URI (preventing inline DOM script execution).
 */
export function BrandLogo({ className = "h-6 w-6" }: BrandLogoProps) {
  const customSvg = useRuntimeContextStore((s) => s.context.brand.customLogoSvg);
  const productName = useRuntimeContextStore((s) => s.context.brand.productName);

  if (customSvg && customSvg.trim().startsWith("<svg")) {
    const src = `data:image/svg+xml;utf8,${encodeURIComponent(customSvg.trim())}`;
    return <img src={src} alt={productName} className={className} />;
  }

  return <OpenLokaLogo className={className} />;
}
