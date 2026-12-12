import {
    AttributionControl,
    Map as MapLibreMap,
    Marker,
    NavigationControl,
    ScaleControl,
    addProtocol,
    setWorkerUrl,
    type GeoJSONSource,
} from 'maplibre-gl';
import { Protocol } from 'pmtiles';
import { useEffect, useRef, useState } from 'react';
import maplibreWorkerUrl from 'maplibre-gl/dist/maplibre-gl-worker.mjs?url';

import 'maplibre-gl/dist/maplibre-gl.css';

// Self-hosted PMTiles built from OpenStreetMap (CLAUDE.md §7.5, §10.1). The
// archive is produced by the scripts in `data/` and placed under `public/tiles/`;
// the URL can be overridden per environment through VITE_MAP_PMTILES_URL.
const PMTILES_URL = import.meta.env.VITE_MAP_PMTILES_URL ?? '/tiles/osm.pmtiles';

const OSM_ATTRIBUTION = '&copy; OpenStreetMap contributors';

// Coarse coastline fallback, clipped from Natural Earth 1:110m (public domain).
const LAND_URL = '/geo/region-land.geojson';

// MapLibre ships its worker as a separate ES module. Bundlers do not copy it
// automatically, so point MapLibre at the asset Vite emits for `?url`.
setWorkerUrl(maplibreWorkerUrl);

// MapLibre refuses to register the same protocol twice, so do it once per page.
let pmtilesRegistered = false;

function registerPmtilesProtocol() {
    if (pmtilesRegistered) return;
    addProtocol('pmtiles', new Protocol().tile);
    pmtilesRegistered = true;
}

/** One volcano marker, taken from MAGMA `volcano/list` plus its official level text. */
export type VolcanoPoint = {
    code: string;
    name: string;
    latitude: number;
    longitude: number;
    /** Magnitude of the official level (1–4); `null` when the source states none. */
    levelRank: number | null;
    /** Level text exactly as MAGMA publishes it. */
    levelText: string;
};

/** GeoJSON FeatureCollection of official CAP VEN hazard polygons (WGS84). */
export type ZoneCollection = {
    type: string;
    features: Array<{
        type: string;
        properties: { area?: string | null } | null;
        geometry: { type: string; coordinates: unknown };
    }>;
};

type Props = {
    volcanoes?: VolcanoPoint[];
    zones?: ZoneCollection | null;
    className?: string;
};

const EMPTY_ZONES: ZoneCollection = { type: 'FeatureCollection', features: [] };

/** Colour per official level rank; the text shown always comes from MAGMA. */
const LEVEL_STYLE: Record<number, { fill: string; label: string }> = {
    1: { fill: '#16a34a', label: 'Level I' },
    2: { fill: '#eab308', label: 'Level II' },
    3: { fill: '#f97316', label: 'Level III' },
    4: { fill: '#dc2626', label: 'Level IV' },
};

const UNKNOWN_STYLE = { fill: '#64748b', label: 'Tanpa tingkat' };

export default function VolcanoMap({ volcanoes = [], zones = null, className = 'h-[480px]' }: Props) {
    const mapRef = useRef<HTMLDivElement>(null);
    const mapInstance = useRef<MapLibreMap | null>(null);
    const markers = useRef<Marker[]>([]);
    const [tilesUnavailable, setTilesUnavailable] = useState(false);
    const [pointer, setPointer] = useState<{ lat: number; lon: number } | null>(null);

    useEffect(() => {
        if (!mapRef.current) return;

        registerPmtilesProtocol();

        const map = new MapLibreMap({
            container: mapRef.current,
            style: {
                version: 8,
                sources: {
                    // Coarse public-domain land silhouette (Natural Earth 1:110m,
                    // clipped to the archipelago). It keeps the map readable when the
                    // detailed PMTiles archive has not been generated yet, and it is
                    // not a third-party tile service.
                    land: { type: 'geojson', data: LAND_URL },
                    osm: {
                        type: 'raster',
                        tiles: [`pmtiles://${PMTILES_URL}/{z}/{x}/{y}`],
                        tileSize: 256,
                        attribution: OSM_ATTRIBUTION,
                    },
                    // Official eruption hazard polygons from CAP VEN, published by
                    // MAGMA. They are drawn exactly as published and are not a KRB.
                    zones: { type: 'geojson', data: EMPTY_ZONES },
                },
                layers: [
                    { id: 'background', type: 'background', paint: { 'background-color': '#0b2a45' } },
                    {
                        id: 'land',
                        type: 'fill',
                        source: 'land',
                        paint: { 'fill-color': '#44614f', 'fill-opacity': 0.95 },
                    },
                    {
                        id: 'land-outline',
                        type: 'line',
                        source: 'land',
                        paint: { 'line-color': '#8fae9b', 'line-width': 0.6, 'line-opacity': 0.7 },
                    },
                    {
                        id: 'osm',
                        type: 'raster',
                        source: 'osm',
                        paint: {
                            // The archive is a plain OSM raster; a little saturation and
                            // contrast keeps the archipelago readable without claiming to
                            // be satellite imagery (that would be a proprietary service).
                            'raster-saturation': 0.35,
                            'raster-contrast': 0.2,
                            'raster-brightness-min': 0.12,
                            'raster-brightness-max': 0.95,
                        },
                    },
                    {
                        id: 'zones-fill',
                        type: 'fill',
                        source: 'zones',
                        paint: { 'fill-color': '#f97316', 'fill-opacity': 0.28 },
                    },
                    {
                        id: 'zones-outline',
                        type: 'line',
                        source: 'zones',
                        paint: { 'line-color': '#fb923c', 'line-width': 2.5, 'line-dasharray': [2, 1.5] },
                    },
                ],
            },
            // Wide archipelago view, matching the national monitoring overview.
            center: [118, -2.5],
            zoom: 3.5,
            minZoom: 3,
            maxZoom: 12,
            attributionControl: false,
        });

        // Fit the whole archipelago regardless of viewport size.
        const fitArchipelago = () => {
            map.fitBounds(
                [
                    [94.5, -11.5],
                    [141.5, 6.5],
                ],
                { padding: 20, duration: 0 },
            );
        };
        map.once('load', fitArchipelago);
        if (map.loaded()) fitArchipelago();

        // The PMTiles archive is generated locally and gitignored, so a fresh
        // checkout has no detailed basemap. Say so instead of showing a silent
        // blank map; the Natural Earth silhouette stays visible underneath.
        map.on('error', () => setTilesUnavailable(true));
        map.on('mousemove', (event) => {
            setPointer({ lat: event.lngLat.lat, lon: event.lngLat.lng });
        });

        map.addControl(new NavigationControl({ showCompass: true }), 'top-right');
        map.addControl(new ScaleControl({ maxWidth: 120, unit: 'metric' }), 'bottom-left');
        map.addControl(new AttributionControl({ compact: true }), 'bottom-right');

        mapInstance.current = map;

        return () => {
            markers.current.forEach((marker) => marker.remove());
            markers.current = [];
            mapInstance.current = null;
            map.remove();
        };
    }, []);

    useEffect(() => {
        const map = mapInstance.current;
        if (!map) return;

        const data: ZoneCollection = zones ?? EMPTY_ZONES;
        const applyZones = () => {
            const source = map.getSource('zones') as GeoJSONSource | undefined;
            void source?.setData(data as unknown as Parameters<GeoJSONSource['setData']>[0]);
            // With an official polygon in hand and no status markers yet, zoom to
            // the published hazard area so its shape is actually readable.
            const bounds = boundsOf(data);
            if (bounds !== null && volcanoes.length === 0) {
                map.fitBounds(bounds, { padding: 80, maxZoom: 10.5, duration: 0 });
            }
        };

        if (map.isStyleLoaded()) {
            applyZones();
        } else {
            map.once('load', applyZones);
        }
    }, [zones, volcanoes.length]);

    useEffect(() => {
        const map = mapInstance.current;
        if (!map) return;

        markers.current.forEach((marker) => marker.remove());
        markers.current = volcanoes.map((volcano) => {
            const style =
                volcano.levelRank === null ? UNKNOWN_STYLE : (LEVEL_STYLE[volcano.levelRank] ?? UNKNOWN_STYLE);
            // A small mountain glyph coloured by level; the name appears when the
            // pointer (or keyboard focus) reaches the marker.
            const element = document.createElement('button');
            element.type = 'button';
            element.setAttribute('aria-label', `${volcano.name}, ${volcano.levelText}`);
            element.className = 'gfc-volcano-marker';
            element.style.setProperty('--marker-fill', style.fill);
            element.innerHTML = `
                <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">
                    <path d="M2.5 20 9 7.5l4 7 2.4-4.2L21.5 20Z" />
                </svg>
                <span class="gfc-volcano-label">${escapeHtml(volcano.name)}</span>
            `;

            return new Marker({ element, anchor: 'center' })
                .setLngLat([volcano.longitude, volcano.latitude])
                .addTo(map);
        });
    }, [volcanoes]);

    return (
        <div className={`relative w-full overflow-hidden rounded-xl bg-[#0b2a45] ${className}`}>
            <div className="h-full w-full" ref={mapRef} />

            {tilesUnavailable && (
                <div className="pointer-events-none absolute inset-x-3 top-3 z-10 flex justify-center">
                    <div className="max-w-md rounded-xl border border-amber-200 bg-amber-50/95 px-3 py-2 text-center shadow-sm">
                        <p className="text-[10px] font-bold text-amber-900">Peta dasar detail belum tersedia</p>
                        <p className="mt-0.5 text-[9px] leading-4 text-amber-900/80">
                            Arsip PMTiles belum dibuat; yang tampil hanya garis besar daratan Natural Earth. Jalankan
                            skrip di <span className="font-mono">data/</span> untuk menghasilkan{' '}
                            <span className="font-mono">public/tiles/osm.pmtiles</span>.
                        </p>
                    </div>
                </div>
            )}

            <LevelLegend counts={countPerLevel(volcanoes)} hasZones={(zones?.features?.length ?? 0) > 0} />

            <p className="absolute right-3 bottom-10 z-10 rounded-md bg-slate-900/75 px-2 py-1 font-mono text-[10px] text-white/90">
                {' '}
                {pointer === null ? 'Lat: — Lon: —' : `Lat: ${pointer.lat.toFixed(5)} Lon: ${pointer.lon.toFixed(5)}`}
            </p>
        </div>
    );
}

/** Escapes user/source text before it is placed in marker HTML. */
function escapeHtml(value: string): string {
    return value.replace(
        /[&<>"']/g,
        (character) =>
            ({
                '&': '&amp;',
                '<': '&lt;',
                '>': '&gt;',
                '"': '&quot;',
                "'": '&#39;',
            })[character] ?? character,
    );
}

/** Bounding box of every polygon ring in the collection, or `null` when empty. */ function boundsOf(
    zones: ZoneCollection,
): [[number, number], [number, number]] | null {
    let minLon = Number.POSITIVE_INFINITY;
    let minLat = Number.POSITIVE_INFINITY;
    let maxLon = Number.NEGATIVE_INFINITY;
    let maxLat = Number.NEGATIVE_INFINITY;

    const visit = (value: unknown): void => {
        if (
            Array.isArray(value) &&
            value.length === 2 &&
            typeof value[0] === 'number' &&
            typeof value[1] === 'number'
        ) {
            minLon = Math.min(minLon, value[0]);
            minLat = Math.min(minLat, value[1]);
            maxLon = Math.max(maxLon, value[0]);
            maxLat = Math.max(maxLat, value[1]);
            return;
        }
        if (Array.isArray(value)) {
            value.forEach(visit);
        }
    };

    zones.features.forEach((feature) => visit(feature.geometry.coordinates));

    if (!Number.isFinite(minLon) || !Number.isFinite(minLat)) return null;
    return [
        [minLon, minLat],
        [maxLon, maxLat],
    ];
}

function countPerLevel(volcanoes: VolcanoPoint[]): Record<number, number> {
    const counts: Record<number, number> = { 1: 0, 2: 0, 3: 0, 4: 0 };
    for (const volcano of volcanoes) {
        if (volcano.levelRank !== null && counts[volcano.levelRank] !== undefined) {
            counts[volcano.levelRank] += 1;
        }
    }
    return counts;
}

function LevelLegend({ counts, hasZones }: { counts: Record<number, number>; hasZones: boolean }) {
    return (
        <aside
            aria-label="Legenda peta"
            className="absolute bottom-3 left-3 z-10 rounded-lg bg-slate-900/80 p-2.5 text-white shadow-lg backdrop-blur-sm"
        >
            <p className="text-[9px] font-bold uppercase tracking-[0.14em] text-white/60">Tingkat aktivitas</p>
            <ul className="mt-1.5 space-y-1">
                {[4, 3, 2, 1].map((rank) => (
                    <li className="flex items-center gap-2 text-[10px]" key={rank}>
                        <span
                            aria-hidden="true"
                            className="h-2.5 w-2.5 rounded-full ring-2 ring-white/80"
                            style={{ backgroundColor: LEVEL_STYLE[rank].fill }}
                        />
                        <span className="text-white/85">{LEVEL_STYLE[rank].label}</span>
                        <span className="ml-auto font-mono text-white/50">{counts[rank]}</span>
                    </li>
                ))}
                {hasZones && (
                    <li className="flex items-center gap-2 border-t border-white/15 pt-1.5 text-[10px]">
                        <span
                            aria-hidden="true"
                            className="h-2.5 w-2.5 rounded-sm border border-dashed border-orange-300 bg-orange-400/40"
                        />
                        <span className="text-white/85">Zona bahaya CAP</span>
                    </li>
                )}
            </ul>
        </aside>
    );
}
