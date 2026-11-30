import type { Messages } from '../copy'
import { ReadResult, type ReadProps } from '../components/ReadResult'

export function MaterialRead<T>({ t, ...props }: ReadProps<T> & { t: Messages }) {
  return <ReadResult {...props} labels={{
    loading: t.loadingMaterials, missing: t.materialMissing, failed: t.materialsFailed, retry: t.retry,
  }} />
}
