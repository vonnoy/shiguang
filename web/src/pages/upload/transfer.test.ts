import { afterEach, describe, expect, it, vi } from 'vitest'
import { UploadError } from '../../api/upload'
import {
  buildUploadItems,
  formatBytes,
  type UploadApiLike,
  uploadChunkedWithRetry,
  withExtension,
} from './transfer'

afterEach(() => {
  vi.unstubAllGlobals()
})

describe('upload transfer helpers', () => {
  it('formats byte sizes', () => {
    expect(formatBytes(512)).toBe('512 B')
    expect(formatBytes(2048)).toBe('2.0 KB')
    expect(formatBytes(5 * 1024 * 1024)).toBe('5.0 MB')
    expect(formatBytes(2 * 1024 ** 3)).toBe('2.00 GB')
  })

  it('keeps file names that already have an extension', () => {
    const file = { name: 'a.jpg', type: 'image/jpeg', lastModified: 1 } as File
    expect(withExtension(file)).toBe(file)
  })

  it('classifies supported/empty files', () => {
    vi.stubGlobal('URL', {
      createObjectURL: () => 'blob:mock',
      revokeObjectURL: () => {},
    })
    const jpg = new File(['x'], 'a.jpg', { type: 'image/jpeg' })
    const txt = new File(['x'], 'notes.txt', { type: 'text/plain' })
    const empty = new File([], 'empty.jpg', { type: 'image/jpeg' })
    const { items, previews } = buildUploadItems([jpg, txt, empty])
    expect(items.map((i) => i.status)).toEqual(['pending', 'error', 'error'])
    expect(items[0].previewUrl).toBe('blob:mock')
    expect(previews).toHaveLength(2)
  })

  it('uploads chunks sequentially and completes', async () => {
    const calls: string[] = []
    const api: UploadApiLike = {
      file: vi.fn(),
      chunkInit: vi.fn(async () => ({ upload_id: 'u1', offset: 0, chunk_size: 4 })),
      chunkAppend: vi.fn(async (_id, offset, chunk) => {
        calls.push(`${offset}:${chunk.size}`)
        return { offset: offset + chunk.size }
      }),
      chunkComplete: vi.fn(async () => ({ uploaded: [], errors: [], duplicates: 0 })),
      chunkCancel: vi.fn(async () => null),
    }
    const fakeFile = {
      name: 'big.mp4',
      size: 10,
      lastModified: 123,
      slice: (start: number, end: number) => ({ size: end - start }),
    } as unknown as File
    const progress: number[] = []
    await uploadChunkedWithRetry(
      fakeFile,
      undefined,
      null,
      new AbortController().signal,
      (n) => progress.push(n),
      api,
    )
    expect(calls).toEqual(['0:4', '4:4', '8:2'])
    expect(progress).toEqual([0, 4, 8, 10])
    expect(api.chunkComplete).toHaveBeenCalledWith('u1')
  })

  it('does not retry 4xx errors from chunk append', async () => {
    const api: UploadApiLike = {
      file: vi.fn(),
      chunkInit: vi.fn(async () => ({ upload_id: 'u1', offset: 0, chunk_size: 4 })),
      chunkAppend: vi.fn(async () => {
        throw new UploadError(400, 'bad offset')
      }),
      chunkComplete: vi.fn(),
      chunkCancel: vi.fn(async () => null),
    }
    const fakeFile = {
      name: 'big.mp4',
      size: 10,
      lastModified: 123,
      slice: (start: number, end: number) => ({ size: end - start }),
    } as unknown as File
    await expect(
      uploadChunkedWithRetry(
        fakeFile,
        undefined,
        null,
        new AbortController().signal,
        undefined,
        api,
      ),
    ).rejects.toBeInstanceOf(UploadError)
    expect(api.chunkAppend).toHaveBeenCalledTimes(1)
  })

  it('re-syncs offset via re-init and retries on 409 conflict', async () => {
    let inits = 0
    let failedOnce = false
    const api: UploadApiLike = {
      file: vi.fn(),
      chunkInit: vi.fn(async () => {
        inits += 1
        return inits === 1
          ? { upload_id: 'u1', offset: 0, chunk_size: 4 }
          : { upload_id: 'u1', offset: 4, chunk_size: 4 }
      }),
      chunkAppend: vi.fn(async (_id, offset, chunk) => {
        if (offset === 0 && !failedOnce) {
          failedOnce = true
          throw new UploadError(409, 'offset conflict')
        }
        return { offset: offset + chunk.size }
      }),
      chunkComplete: vi.fn(async () => ({ uploaded: [], errors: [], duplicates: 0 })),
      chunkCancel: vi.fn(async () => null),
    }
    const fakeFile = {
      name: 'big.mp4',
      size: 10,
      lastModified: 123,
      slice: (start: number, end: number) => ({ size: end - start }),
    } as unknown as File
    await uploadChunkedWithRetry(
      fakeFile,
      undefined,
      null,
      new AbortController().signal,
      undefined,
      api,
    )
    expect(api.chunkInit).toHaveBeenCalledTimes(2)
    expect(api.chunkComplete).toHaveBeenCalledWith('u1')
  })

  it('forwards per-chunk upload progress into overall file progress', async () => {
    const api: UploadApiLike = {
      file: vi.fn(),
      chunkInit: vi.fn(async () => ({ upload_id: 'u1', offset: 0, chunk_size: 4 })),
      chunkAppend: vi.fn(async (_id, offset, chunk, _signal, onProgress) => {
        onProgress?.(1, chunk.size)
        return { offset: offset + chunk.size }
      }),
      chunkComplete: vi.fn(async () => ({ uploaded: [], errors: [], duplicates: 0 })),
      chunkCancel: vi.fn(async () => null),
    }
    const fakeFile = {
      name: 'big.mp4',
      size: 6,
      lastModified: 123,
      slice: (start: number, end: number) => ({ size: end - start }),
    } as unknown as File
    const progress: number[] = []
    await uploadChunkedWithRetry(
      fakeFile,
      undefined,
      null,
      new AbortController().signal,
      (n) => progress.push(n),
      api,
    )
    expect(progress).toEqual([0, 1, 4, 5, 6])
    expect(api.chunkComplete).toHaveBeenCalledWith('u1')
  })

  it('aborts immediately when signal is already aborted', async () => {
    const controller = new AbortController()
    controller.abort()
    const api: UploadApiLike = {
      file: vi.fn(),
      chunkInit: vi.fn(),
      chunkAppend: vi.fn(),
      chunkComplete: vi.fn(),
      chunkCancel: vi.fn(async () => null),
    }
    const fakeFile = { name: 'a.jpg', size: 1 } as File
    const { uploadSmallWithRetry } = await import('./transfer')
    await expect(
      uploadSmallWithRetry(fakeFile, undefined, null, controller.signal, undefined, api),
    ).rejects.toMatchObject({ message: '已取消' })
    expect(api.file).not.toHaveBeenCalled()
  })
})
