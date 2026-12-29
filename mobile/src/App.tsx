import React, { useEffect, useState } from "react";
import type { Snapshot } from "./lib/link";
import {
  keyboardAvailable,
  markSetupSeen,
  setupSeen,
  setupStatus,
  setupVersionSeen,
  takeSetupRequest,
} from "./lib/setup";
import { useLink } from "./lib/useLink";
import { KeyboardSetup } from "./screens/KeyboardSetup";
import { MainScreen } from "./screens/MainScreen";
import { PairScreen } from "./screens/PairScreen";

export const App: React.FC = () => {
  const snapshot = useLink();
  // Pairing another computer, or again with one that forgot this phone.
  const [pairing, setPairing] = useState(false);

  if (!snapshot) return null;

  return (
    <>
      {/* Opaque behind the status bar, so nothing scrolls through the clock. */}
      <div className="status-bar-cover" />
      <Screen snapshot={snapshot} pairing={pairing} setPairing={setPairing} />
    </>
  );
};

const Screen: React.FC<{
  snapshot: Snapshot;
  pairing: boolean;
  setPairing: (pairing: boolean) => void;
}> = ({ snapshot, pairing, setPairing }) => {
  // The bubble and keyboard setup: offered once after pairing and once more
  // when it gains a step, opened from settings, or asked for by the bubble or
  // keyboard when it's missing something.
  const [setup, setSetup] = useState<"offered" | "opened" | null>(null);
  // Offered before, without the bubble: that step is pointed out.
  const [returning, setReturning] = useState(false);
  useEffect(() => {
    const check = () => {
      if (document.visibilityState === "visible" && takeSetupRequest()) {
        setSetup("opened");
      }
    };
    check();
    document.addEventListener("visibilitychange", check);
    return () => document.removeEventListener("visibilitychange", check);
  }, []);

  const paired = snapshot.link !== "unpaired" && !pairing;
  useEffect(() => {
    if (!paired || setupSeen() || !keyboardAvailable()) return;
    const before = setupVersionSeen();
    markSetupSeen();
    const status = setupStatus();
    if (status?.bubbleEnabled && status.keyboardSelected) return;
    setReturning(before > 0);
    setSetup("offered");
  }, [paired]);

  if (setup && paired) {
    return (
      <KeyboardSetup
        fromSettings={setup === "opened"}
        highlightBubble={returning && setup === "offered"}
        onDone={() => setSetup(null)}
      />
    );
  }

  if (snapshot.link === "unpaired" || pairing) {
    return (
      <PairScreen
        onPaired={() => setPairing(false)}
        onBack={
          pairing && snapshot.link !== "unpaired"
            ? () => setPairing(false)
            : undefined
        }
      />
    );
  }

  return (
    <MainScreen
      snapshot={snapshot}
      onPair={() => setPairing(true)}
      onKeyboardSetup={() => setSetup("opened")}
    />
  );
};
