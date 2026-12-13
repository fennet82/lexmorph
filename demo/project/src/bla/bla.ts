import { blaHelper } from "bla-lib";

// bla: looks up one record
export interface BlaOptions {
  blaCount: number;
}

export function getBlaById(id: number): BlaOptions {
  return { blaCount: blaHelper(id) };
}
