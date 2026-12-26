#include "ckpe_load_lab/readonly_prep_pipeline.hpp"
#include <filesystem>
#include <fstream>
#include <iomanip>
#include <iostream>
#include <iterator>
using namespace ckpe_load_lab;

int main(int argc, char** argv) {
    if (argc != 4) return 1;
    std::ifstream input(argv[1], std::ios::binary);
    if (!input) return 2;
    std::vector<uint8_t> bytes((std::istreambuf_iterator<char>(input)), {});
    MemoryReadOnlySource source(1, std::move(bytes));
    ZlibRuntime z;
    std::string err;
    if (!z.load_from_trusted_path(std::filesystem::path(argv[3]).wstring(), &err)) {
        std::cerr << err;
        return 3;
    }
    auto index = index_plugin_readonly(source);
    if (index.status != IndexStatus::Ok) return 4;
    std::ofstream out(argv[2], std::ios::binary);
    auto summary = run_sequential_reference(source, index, z, 65536, [&](const PreparedRecord& rec) {
        const auto& d = rec.desc;
        out << std::dec << d.seq_index << ' ' << d.file_offset << ' ' << d.payload_offset << ' '
            << d.type4 << ' ' << d.form_id << ' ' << d.flags << ' ' << d.payload_size << ' '
            << d.declared_uncompressed_size << ' ' << d.is_compressed << ':';
        for (auto b : *rec.payload) out << std::hex << std::setfill('0') << std::setw(2) << unsigned(b);
        out << '\n';
        return bool(out);
    });
    out.close();
    std::cerr << z.backend_name() << " records=" << summary.records_emitted << '\n';
    return summary.status == PrepStatus::Ok && summary.records_emitted == index.records.size() && out ? 0 : 5;
}
