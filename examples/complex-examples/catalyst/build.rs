use struct_patch::Substrate;

fn main() {
    substrate::Base::expose();
    substrate::Config::expose();
    substrate::Log::expose();
    substrate::Connect::expose();
    substrate::Tls::expose();
    substrate::Server::expose();
}
