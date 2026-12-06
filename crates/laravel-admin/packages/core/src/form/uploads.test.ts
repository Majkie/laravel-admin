import { describe, expect, it } from 'vitest';
import { acceptsFile, checkFile, formatBytes, isUploadToken, moveEntry, uploadedValues } from './uploads';

describe('acceptsFile', () => {
    const png = { name: 'Photo.PNG', type: 'image/png' };

    it('accepts everything without patterns', () => {
        expect(acceptsFile(png, [])).toBe(true);
    });

    it('matches families, exact types and extensions', () => {
        expect(acceptsFile(png, ['image/*'])).toBe(true);
        expect(acceptsFile(png, ['application/pdf'])).toBe(false);
        expect(acceptsFile(png, ['image/png'])).toBe(true);
        expect(acceptsFile(png, ['.png'])).toBe(true);
        expect(acceptsFile(png, ['png'])).toBe(true);
        expect(acceptsFile({ name: 'rows.csv', type: '' }, ['application/pdf', '.csv'])).toBe(true);
    });

    it('never lets SVG through a family', () => {
        expect(acceptsFile({ name: 'x.svg', type: 'image/svg+xml' }, ['image/*'])).toBe(false);
    });
});

describe('checkFile', () => {
    it('reports size and type problems', () => {
        const file = { name: 'a.pdf', type: 'application/pdf', size: 3 * 1024 };
        expect(checkFile(file, { maxSize: 2 })).toContain('larger than 2 KB');
        expect(checkFile(file, { minSize: 4 })).toContain('at least 4 KB');
        expect(checkFile(file, { acceptedTypes: ['image/*'] })).toContain('not accepted');
        expect(checkFile(file, { maxSize: 5, acceptedTypes: ['application/pdf'] })).toBeNull();
    });
});

describe('helpers', () => {
    it('formats bytes', () => {
        expect(formatBytes(500)).toBe('500 B');
        expect(formatBytes(1536)).toBe('1.5 KB');
        expect(formatBytes(5 * 1024 * 1024)).toBe('5 MB');
    });

    it('moves items', () => {
        expect(moveEntry(['a', 'b', 'c'], 0, 2)).toEqual(['b', 'c', 'a']);
        expect(moveEntry(['a', 'b'], 1, 5)).toEqual(['a', 'b']);
    });

    it('reads field values and tokens', () => {
        expect(uploadedValues('a.png')).toEqual(['a.png']);
        expect(uploadedValues(['a', '', 3, 'b'])).toEqual(['a', 'b']);
        expect(uploadedValues(null)).toEqual([]);
        expect(isUploadToken('upload:abc')).toBe(true);
        expect(isUploadToken('uploads/abc.png')).toBe(false);
    });
});
