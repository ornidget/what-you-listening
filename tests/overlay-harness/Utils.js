// Stubs de teste: o harness não tem o Utils real do overlay.
export const IsEmpty = (v) => v == null || v === '';
export const GetURLParams = () => new URLSearchParams(process.env.HARNESS_QS || '');
export const NormalizeMetadata = () => null;
