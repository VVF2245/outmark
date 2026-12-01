// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import { backTarget, initialNavigation, open, type Navigation, type Screen } from "./navigation.ts";

const home: Screen = { name: "home" };
const jobs: Screen = { name: "jobs" };
const settings: Screen = { name: "settings" };
const toolA: Screen = { name: "tool", id: "a" };
const toolB: Screen = { name: "tool", id: "b" };

/** Opens the screens in order, from the start of the app. */
function visit(...screens: Screen[]): Navigation {
  return screens.reduce(open, initialNavigation);
}

test("starts at home, with nothing to go back to", () => {
  assert.deepEqual(initialNavigation.screen, home);
  assert.equal(backTarget(initialNavigation), null);
});

test("opening a screen shows it", () => {
  for (const screen of [home, toolA, jobs, settings]) {
    assert.deepEqual(visit(toolB, screen).screen, screen);
  }
});

test("a tool has no back button", () => {
  assert.equal(backTarget(visit(toolA)), null);
  assert.equal(backTarget(visit(toolA, jobs, toolA)), null);
});

test("jobs and settings go back to the tool", () => {
  assert.deepEqual(backTarget(visit(toolA, jobs)), toolA);
  assert.deepEqual(backTarget(visit(toolA, settings)), toolA);
});

test("jobs and settings are never back targets", () => {
  assert.deepEqual(backTarget(visit(toolA, jobs, settings)), toolA);
  assert.deepEqual(backTarget(visit(toolA, settings, jobs)), toolA);
  assert.equal(backTarget(visit(jobs, settings)), null);
  assert.equal(backTarget(visit(settings, jobs)), null);
});

test("the tool is kept however many times the user switches between jobs and settings", () => {
  const switches = Array.from({ length: 60 }, (_, i) => (i % 2 === 0 ? jobs : settings));
  assert.deepEqual(backTarget(visit(toolA, ...switches)), toolA);
});

test("goes back to the last tool opened", () => {
  assert.deepEqual(backTarget(visit(toolA, toolB, settings)), toolB);
});

test("home forgets the tool", () => {
  assert.equal(backTarget(visit(toolA, home, settings)), null);
});

test("does not change the previous state", () => {
  const before = visit(toolA, jobs);
  const snapshot = structuredClone(before);
  open(before, settings);
  open(before, home);
  assert.deepEqual(before, snapshot);
});
