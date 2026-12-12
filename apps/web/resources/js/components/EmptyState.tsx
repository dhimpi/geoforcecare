import Icon, { type IconName } from './Icon';

type Props = {
    title: string;
    description: string;
    /** Short context label, e.g. the mode or the missing integration. */
    badge?: string;
    icon?: IconName;
};

/**
 * Honest placeholder for a screen whose data source is not connected yet.
 * GFC never fills these gaps with sample or inferred values.
 */
export default function EmptyState({ title, description, badge, icon = 'live' }: Props) {
    return (
        <section className="flex flex-col items-center justify-center rounded-2xl border border-dashed border-slate-300 bg-white/70 px-6 py-12 text-center">
            <span className="flex h-12 w-12 items-center justify-center rounded-2xl border border-slate-200 bg-slate-50 text-slate-400">
                <Icon name={icon} className="h-5 w-5" />
            </span>
            {badge !== undefined && (
                <span className="mt-4 rounded-full bg-slate-100 px-3 py-1 text-[9px] font-bold uppercase tracking-[0.16em] text-slate-500">
                    {badge}
                </span>
            )}
            <h2 className="mt-3 text-sm font-bold text-slate-800">{title}</h2>
            <p className="mt-2 max-w-md text-[11px] leading-5 text-slate-500">{description}</p>
        </section>
    );
}
