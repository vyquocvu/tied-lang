import { fileURLToPath } from 'node:url';
import { defineTiedTests } from '../src/jest.js';

defineTiedTests(fileURLToPath(new URL('./fixtures/tied_sample_test.tied', import.meta.url)), test);
