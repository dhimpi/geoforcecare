interface Props {
    className?: string;
}

/**
 * GeoForceCare mark: a trail network read as a mountain peak. The apex node is
 * amber, the base nodes and edges are the brand green.
 */
export default function BrandMark({ className = 'h-10 w-10' }: Props) {
    return (
        <svg
            aria-hidden="true"
            className={className}
            fill="none"
            role="img"
            viewBox="0 0 96 96"
            xmlns="http://www.w3.org/2000/svg"
        >
            <g stroke="#14503c" strokeLinecap="round" strokeLinejoin="round" strokeWidth={8}>
                <path d="M48 24 22 70" />
                <path d="M48 24 74 70" />
                <path d="M22 70h52" />
                <path d="M22 70 11 81" />
                <path d="M74 70 85 81" />
            </g>
            <circle cx="22" cy="70" fill="#14503c" r="6" />
            <circle cx="74" cy="70" fill="#14503c" r="6" />
            <circle cx="48" cy="24" fill="#f2a11d" r="10" />
        </svg>
    );
}
