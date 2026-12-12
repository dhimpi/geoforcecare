import type { ReactNode } from 'react';

export type IconName = 'live' | 'posko' | 'booking' | 'audit' | 'evaluasi' | 'simulasi';

const PATHS: Record<IconName, ReactNode> = {
    live: <path d="M3 12h3l2.5-7 4 14 2.5-7H21" />,
    posko: (
        <>
            <path d="M16 19v-1.5a3.5 3.5 0 0 0-3.5-3.5h-5A3.5 3.5 0 0 0 4 17.5V19" />
            <circle cx="10" cy="7.5" r="3" />
            <path d="M17 11a2.5 2.5 0 1 0 0-5" />
            <path d="M20 19v-1.5a3.5 3.5 0 0 0-2-3.15" />
        </>
    ),
    booking: (
        <>
            <path d="M12 21s7-5.5 7-11a7 7 0 1 0-14 0c0 5.5 7 11 7 11Z" />
            <circle cx="12" cy="10" r="2.5" />
        </>
    ),
    audit: (
        <>
            <path d="M12 3l7 3v6c0 4.5-3 7.5-7 9-4-1.5-7-4.5-7-9V6l7-3Z" />
            <path d="m9 12 2 2 4-4" />
        </>
    ),
    evaluasi: (
        <>
            <path d="M4 19v-6" />
            <path d="M10 19V5" />
            <path d="M16 19v-9" />
            <path d="M3 21h18" />
        </>
    ),
    simulasi: (
        <>
            <path d="M9 3h6" />
            <path d="M10 3v6l-5 9a2 2 0 0 0 1.8 3h10.4a2 2 0 0 0 1.8-3l-5-9V3" />
            <path d="M7.5 15h9" />
        </>
    ),
};

export default function Icon({ name, className }: { name: IconName; className?: string }) {
    return (
        <svg
            aria-hidden="true"
            className={className}
            fill="none"
            stroke="currentColor"
            strokeLinecap="round"
            strokeLinejoin="round"
            strokeWidth="1.7"
            viewBox="0 0 24 24"
        >
            {PATHS[name]}
        </svg>
    );
}
