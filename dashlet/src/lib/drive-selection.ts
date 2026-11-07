export function isDriveVisible(name: string, selection: { all_drives: boolean; drives: readonly string[] }): boolean {
  return selection.all_drives || selection.drives.includes(name);
}
