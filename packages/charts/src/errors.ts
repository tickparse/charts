/** Stable machine-readable categories for public API failures. */
export type ChartErrorCode =
  | "disposed"
  | "invalid_handle"
  | "stale_handle"
  | "invalid_data"
  | "invalid_options"
  | "shortcut_conflict"
  | "unsupported_operation"
  | "reentrant_call"
  | "serialization_error"
  | "persistence_version_error"
  | "extension_error"
  | "renderer_platform_error"
  | "resource_limit"
  | "complete_build_required"
  | "license_required";

/** Public error thrown for predictable chart, handle, validation, persistence, and platform failures. */
export class ChartError extends Error {
  override readonly name = "ChartError";

  constructor(
    readonly code: ChartErrorCode,
    message: string,
  ) {
    super(`charts: ${message}`);
  }
}
