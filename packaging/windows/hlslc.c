// hlslc <shaders.hlsl> <entry> <profile> <out>: biên dịch HLSL bằng d3dcompiler_47.dll nằm cạnh file exe, như `fxc /O3`.
#include <windows.h>
#include <d3dcompiler.h>
#include <stdio.h>
typedef HRESULT(WINAPI *compile_fn)(LPCWSTR, const D3D_SHADER_MACRO *, ID3DInclude *, LPCSTR, LPCSTR, UINT, UINT,
                                    ID3DBlob **, ID3DBlob **);
int main(int argc, char **argv) {
    if (argc != 5) return 2;
    HMODULE lib = LoadLibraryA("d3dcompiler_47.dll");
    compile_fn compile = lib ? (compile_fn)(void *)GetProcAddress(lib, "D3DCompileFromFile") : NULL;
    if (!compile) return fprintf(stderr, "thiếu d3dcompiler_47.dll\n"), 3;
    WCHAR source[MAX_PATH];
    MultiByteToWideChar(CP_UTF8, 0, argv[1], -1, source, MAX_PATH);
    ID3DBlob *code = NULL, *log = NULL;
    HRESULT hr = compile(source, NULL, D3D_COMPILE_STANDARD_FILE_INCLUDE, argv[2], argv[3],
                         D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &code, &log);
    if (log) fprintf(stderr, "%s", (char *)log->lpVtbl->GetBufferPointer(log));
    if (FAILED(hr)) return fprintf(stderr, "%s: 0x%08lx\n", argv[2], hr), 1;
    FILE *out = fopen(argv[4], "wb");
    size_t size = code->lpVtbl->GetBufferSize(code);
    return !out || fwrite(code->lpVtbl->GetBufferPointer(code), 1, size, out) != size || fclose(out);
}
