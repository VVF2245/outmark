import { useEffect, useRef } from "react";
import type { Incoming } from "../../shared/launch";

/**
 * Hands the files that came from outside (the command line) to the tool screen, once per
 * delivery. They go through `addPaths`, the same path as a drop: same type filter, same list,
 * same notice. `onTaken` lets App forget the delivery so a later visit does not add it again.
 */
export function useIncomingFiles(
  incoming: Incoming | undefined,
  onTaken: (id: number) => void,
  addPaths: (paths: string[]) => void,
): void {
  const latest = useRef({ onTaken, addPaths });
  latest.current = { onTaken, addPaths };
  const id = incoming?.id;
  useEffect(() => {
    if (incoming === undefined) return;
    latest.current.addPaths(incoming.paths);
    latest.current.onTaken(incoming.id);
    // one run per delivery: `id` is what tells deliveries apart
  }, [id]);
}
