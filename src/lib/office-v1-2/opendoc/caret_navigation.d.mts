interface ModelPosition { node: string; offset: number }
export function createVerticalGoal(): {
	columnFor(direction: string, focus: ModelPosition, measure: () => number | null): number | null;
	keep(x: number | null, landed: ModelPosition): void;
	clear(): void;
};
